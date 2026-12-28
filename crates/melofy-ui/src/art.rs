//! Covers of rows and tiles: loaded only while they can be seen, in the size that is shown, with a
//! fixed limit for what stays in memory.

use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use melofy_api::{AlbumId, Cover, Library, Playlist, Rgb};
use slint::{ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer, TimerMode};

use crate::app::{App, post};

/// Side of a small cover in rows, in logical pixels.
pub const THUMB: f32 = 44.0;
/// Most of the waiting is for the network, so a few threads help; more would only cost memory.
const THREADS: usize = 3;
/// How round the corners are, as a part of the side. The window uses the same numbers for the
/// plate that stands in for a picture.
pub const ROUND_THUMB: f32 = 0.22;
pub const ROUND_TILE: f32 = 0.12;
pub const ROUND_LARGE: f32 = 0.08;

pub type Picture = SharedPixelBuffer<Rgba8Pixel>;

/// What a picture shows: one cover, or four of them for a playlist.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Art {
    One(AlbumId),
    Four([AlbumId; 4]),
}

impl Art {
    pub fn of_list(list: &Playlist) -> Option<Self> {
        match list.covers[..] {
            [a, b, c, d, ..] => Some(Art::Four([a, b, c, d])),
            [first, ..] => Some(Art::One(first)),
            [] => None,
        }
    }
}

/// The sizes in lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Size {
    Tile,
    Thumb,
    /// New albums in the floating menu.
    Fresh,
}

/// Who wants pictures. A new wish of one replaces only its own old one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Asker {
    List,
    /// Songs on the shelves of the front page.
    Picks,
    Search,
    Menu,
    Queue,
}

/// A cover as a picture of exactly this side with round corners, or nothing if there is none. The
/// software renderer does not smooth what it has to scale.
pub fn load(library: &dyn Library, art: Art, side: u32, rounding: f32) -> Option<Picture> {
    let mut picture = match art {
        Art::One(album) => fit(square(&library.cover(album, side)?)?, side),
        Art::Four(albums) => mosaic(library, albums, side),
    };
    round(&mut picture, rounding);
    Some(picture)
}

pub fn square(cover: &Cover) -> Option<Picture> {
    let side = cover.side;
    (side > 0 && cover.rgba.len() == side as usize * side as usize * 4)
        .then(|| Picture::clone_from_slice(&cover.rgba, side, side))
}

/// The same picture with another side, smoothly enlarged. A library never enlarges a cover.
pub fn fit(picture: Picture, side: u32) -> Picture {
    if picture.width() == side && picture.height() == side || picture.width() == 0 || picture.height() == 0 {
        return picture;
    }
    let (width, height) = (picture.width() as usize, picture.height() as usize);
    let from = picture.as_slice();
    // Both neighbours of each new column or row, and how much the second one counts.
    let places = |size: usize| -> Vec<(usize, usize, f32)> {
        let step = size as f32 / side as f32;
        let place = |at: u32| ((at as f32 + 0.5) * step - 0.5).clamp(0.0, size as f32 - 1.0);
        (0..side).map(place).map(|at| (at as usize, (at as usize + 1).min(size - 1), at.fract())).collect()
    };
    let (columns, rows) = (places(width), places(height));
    let mut to = Picture::new(side, side);
    for (line, (top, foot, down)) in to.make_mut_slice().chunks_exact_mut(side as usize).zip(rows) {
        for (pixel, (left, right, along)) in line.iter_mut().zip(&columns) {
            let mix = |part: fn(&Rgba8Pixel) -> u8| {
                let row = |y: usize| {
                    let (a, b) = (f32::from(part(&from[y * width + left])), f32::from(part(&from[y * width + right])));
                    a + (b - a) * along
                };
                let (a, b) = (row(top), row(foot));
                (a + (b - a) * down).round() as u8
            };
            *pixel = Rgba8Pixel::new(mix(|p| p.r), mix(|p| p.g), mix(|p| p.b), mix(|p| p.a));
        }
    }
    to
}

fn mosaic(library: &dyn Library, albums: [AlbumId; 4], side: u32) -> Picture {
    // With an odd side the parts share the line in the middle.
    let half = side.div_ceil(2).max(1);
    let side = side.max(1);
    let mut picture = Picture::new(side, side);
    let pixels = picture.make_mut_slice();
    for (place, album) in albums.into_iter().enumerate() {
        let part = library.cover(album, half).as_ref().and_then(square);
        let plain = library.album(album).map_or(Rgb(128, 124, 136), |album| album.spine);
        let (left, top) = (place as u32 % 2 * (side - half), place as u32 / 2 * (side - half));
        for y in 0..half {
            for x in 0..half {
                // A cover is never enlarged by the library, so a very small one is spread here.
                let pixel = part.as_ref().map_or(Rgba8Pixel::new(plain.0, plain.1, plain.2, 255), |part| {
                    let at = |value: u32| value * part.width() / half;
                    part.as_slice()[(at(y) * part.width() + at(x)) as usize]
                });
                pixels[((top + y) * side + left + x) as usize] = pixel;
            }
        }
    }
    picture
}

/// Cuts the corners in the picture itself. The renderer then draws a plain image, which costs
/// nothing; a round clip would need a layer of its own for each cover.
pub fn round(picture: &mut Picture, rounding: f32) {
    let side = picture.width().min(picture.height()) as usize;
    let radius = side as f32 * rounding;
    let width = picture.width() as usize;
    let height = picture.height() as usize;
    let pixels = picture.make_mut_slice();
    for y in 0..radius.ceil() as usize {
        for x in 0..radius.ceil() as usize {
            let away = (radius - x as f32 - 0.5).hypot(radius - y as f32 - 0.5);
            let part = (radius - away + 0.5).clamp(0.0, 1.0);
            if part < 1.0 {
                for (x, y) in [(x, y), (width - 1 - x, y), (x, height - 1 - y), (width - 1 - x, height - 1 - y)] {
                    pixels[y * width + x].a = (part * 255.0).round() as u8;
                }
            }
        }
    }
}

type Wish = (Size, Art, u32);

#[derive(Default)]
struct Waiting {
    wishes: VecDeque<Wish>,
    /// Being loaded now, so that nobody loads it twice.
    busy: Vec<Wish>,
    ended: bool,
}

#[derive(Default)]
struct Pool {
    waiting: Mutex<Waiting>,
    bell: Condvar,
}

impl Pool {
    fn lock(&self) -> MutexGuard<'_, Waiting> {
        // A thread that failed leaves a list that is still good.
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn work(&self, library: &dyn Library) {
        loop {
            let mut waiting = self.lock();
            let wish = loop {
                if waiting.ended {
                    return;
                }
                if let Some(wish) = waiting.wishes.pop_front() {
                    break wish;
                }
                waiting = self.bell.wait(waiting).unwrap_or_else(PoisonError::into_inner);
            };
            waiting.busy.push(wish);
            drop(waiting);
            let (size, art, side) = wish;
            let picture = load(library, art, side, if size == Size::Thumb { ROUND_THUMB } else { ROUND_TILE });
            self.lock().busy.retain(|busy| *busy != wish);
            post(move |app| app.art_arrived(wish, picture));
        }
    }
}

struct Kept {
    /// `None`: there is no picture.
    image: Option<Image>,
    side: u32,
    bytes: usize,
    used: u64,
}

struct Store {
    side: u32,
    most: usize,
    kept: HashMap<Art, Kept>,
    bytes: usize,
    clock: u64,
}

impl Store {
    fn new(most: usize) -> Self {
        Self { side: 0, most, kept: HashMap::new(), bytes: 0, clock: 0 }
    }

    /// The picture, and whether it has the right size. One of an old size stands in until the new
    /// one is there.
    fn get(&mut self, art: Art) -> Option<(Option<Image>, bool)> {
        self.clock += 1;
        let kept = self.kept.get_mut(&art)?;
        kept.used = self.clock;
        Some((kept.image.clone(), kept.side == self.side))
    }

    fn keep(&mut self, art: Art, image: Option<Image>, bytes: usize) {
        self.clock += 1;
        if let Some(old) = self.kept.insert(art, Kept { image, side: self.side, bytes, used: self.clock }) {
            self.bytes -= old.bytes;
        }
        self.bytes += bytes;
        while self.bytes > self.most {
            let Some(oldest) = self.kept.iter().min_by_key(|(_, kept)| kept.used).map(|(id, _)| *id) else { break };
            if let Some(gone) = self.kept.remove(&oldest) {
                self.bytes -= gone.bytes;
            }
        }
    }
}

pub struct ArtState {
    pool: Arc<Pool>,
    tiles: Store,
    thumbs: Store,
    fresh: Store,
    /// Sides of tiles and thumbs to come, while the window is being resized.
    coming: Option<(u32, u32)>,
    /// With the side: after a change of size the same covers are needed again.
    wanted: HashMap<Asker, (Size, u32, Vec<Art>)>,
}

impl ArtState {
    pub fn start(library: &Arc<dyn Library>) -> std::io::Result<Self> {
        let pool = Arc::new(Pool::default());
        for _ in 0..THREADS {
            let (pool, library) = (pool.clone(), library.clone());
            std::thread::Builder::new().name("melofy-ui-art".into()).spawn(move || pool.work(&*library))?;
        }
        // About three screens of tiles and ten of rows on a display of ordinary density.
        Ok(Self::new(pool))
    }

    fn new(pool: Arc<Pool>) -> Self {
        Self {
            pool,
            tiles: Store::new(16 << 20),
            thumbs: Store::new(3 << 20),
            fresh: Store::new(1 << 20),
            coming: None,
            wanted: HashMap::new(),
        }
    }

    fn store(&mut self, size: Size) -> &mut Store {
        match size {
            Size::Tile => &mut self.tiles,
            Size::Thumb => &mut self.thumbs,
            Size::Fresh => &mut self.fresh,
        }
    }

    fn set_sides(&mut self, (tile, thumb): (u32, u32)) {
        (self.tiles.side, self.thumbs.side) = (tile, thumb);
    }

    pub fn set_fresh_side(&mut self, side: u32) {
        self.fresh.side = side;
    }

    /// The picture if it is there, otherwise nothing and a note in `missing`.
    pub fn find(&mut self, size: Size, art: Option<Art>, missing: &mut Vec<Art>) -> Image {
        let Some(art) = art else { return Image::default() };
        match self.store(size).get(art) {
            Some((image, right)) => {
                if !right {
                    missing.push(art);
                }
                image.unwrap_or_default()
            }
            None => {
                missing.push(art);
                Image::default()
            }
        }
    }

    /// What `asker` can show but does not have yet, the most important first.
    pub fn ask(&mut self, asker: Asker, size: Size, missing: Vec<Art>) {
        let side = self.store(size).side;
        let old = self.wanted.insert(asker, (size, side, missing));
        if old.as_ref() == self.wanted.get(&asker) {
            return;
        }
        let mut askers: Vec<_> = self.wanted.iter().collect();
        askers.sort_by_key(|(asker, _)| **asker);
        let mut waiting = self.pool.lock();
        // Fast scrolling leaves wishes nobody waits for any more.
        waiting.wishes.clear();
        for (_, (size, side, arts)) in askers {
            for art in arts {
                let wish = (*size, *art, *side);
                if !waiting.busy.contains(&wish) && !waiting.wishes.contains(&wish) {
                    waiting.wishes.push_back(wish);
                }
            }
        }
        if !waiting.wishes.is_empty() {
            self.pool.bell.notify_all();
        }
    }

    /// The library has changed: an album without a cover may have one now.
    pub fn look_again(&mut self) {
        for store in [&mut self.tiles, &mut self.thumbs, &mut self.fresh] {
            store.kept.retain(|_, kept| kept.image.is_some());
        }
        self.wanted.clear();
    }
}

impl Drop for ArtState {
    fn drop(&mut self) {
        self.pool.lock().ended = true;
        self.pool.bell.notify_all();
    }
}

impl App {
    /// Pictures have exactly as many pixels as are shown. While the window is being resized the old
    /// ones stand in, and the new ones are asked for once it rests.
    pub fn set_art_sides(&self, tile: f32) {
        let scale = self.window.window().scale_factor();
        let sides = ((tile * scale).round() as u32, (THUMB * scale).round() as u32);
        let mut art = self.art.borrow_mut();
        if art.tiles.kept.is_empty() || (art.tiles.side, art.thumbs.side) == sides {
            art.set_sides(sides);
            art.coming = None;
            return self.timers.art_sides.stop();
        }
        if art.coming.replace(sides) != Some(sides) {
            let rested = move || post(move |app| app.new_art_sides(sides));
            self.timers.art_sides.start(TimerMode::SingleShot, Duration::from_millis(180), rested);
        }
    }

    fn new_art_sides(&self, sides: (u32, u32)) {
        {
            let mut art = self.art.borrow_mut();
            if art.coming != Some(sides) {
                return;
            }
            art.set_sides(sides);
        }
        self.show_art();
    }

    /// Fills in the pictures that are there, and asks for the others.
    fn show_art(&self) {
        self.show_rows(true);
        self.show_queue_rows(true);
        self.fill_found();
        self.fill_fresh();
    }

    fn art_arrived(self: &Rc<Self>, (size, art, side): Wish, picture: Option<Picture>) {
        {
            let mut state = self.art.borrow_mut();
            let store = state.store(size);
            if store.side != side {
                return;
            }
            let bytes = picture.as_ref().map_or(0, |p| p.as_bytes().len());
            store.keep(art, picture.map(Image::from_rgba8), bytes);
        }
        // Several often come together; they share one drawing.
        if !self.timers.art.running() {
            let show = self.on(|app, ()| app.show_art());
            self.timers.art.start(TimerMode::SingleShot, Duration::from_millis(16), move || show(()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_oldest_pictures_go_first() {
        let mut store = Store::new(4000);
        let art = |id| Art::One(AlbumId(id));
        for id in 0..5 {
            store.keep(art(id), None, 1000);
            store.get(art(0));
        }
        assert!(store.bytes <= store.most);
        assert!(store.get(art(0)).is_some() && store.get(art(1)).is_none() && store.get(art(4)).is_some());
        store.keep(art(4), None, 0);
        assert_eq!(store.bytes, 3000);
    }

    #[test]
    fn the_same_covers_are_asked_for_again_in_a_new_size() {
        let mut state = ArtState::new(Arc::default());
        let art = Art::One(AlbumId(1));
        state.set_sides((160, 44));
        state.ask(Asker::List, Size::Tile, vec![art]);
        // A thread has taken the wish; its picture will be of the wrong size.
        state.pool.lock().wishes.clear();
        state.ask(Asker::List, Size::Tile, vec![art]);
        assert!(state.pool.lock().wishes.is_empty(), "nothing has changed");
        state.tiles.keep(art, Some(Image::from_rgba8(Picture::new(160, 160))), 1000);
        state.set_sides((320, 88));
        let mut missing = Vec::new();
        assert_eq!(state.find(Size::Tile, Some(art), &mut missing).size().width, 160, "the old one stands in");
        state.ask(Asker::List, Size::Tile, missing);
        assert_eq!(state.pool.lock().wishes, [(Size::Tile, art, 320)]);
    }

    #[test]
    fn a_small_cover_is_enlarged_smoothly() {
        let mut picture = Picture::new(2, 2);
        for (at, pixel) in picture.make_mut_slice().iter_mut().enumerate() {
            *pixel = if at % 2 == 0 { Rgba8Pixel::new(0, 0, 0, 255) } else { Rgba8Pixel::new(200, 200, 200, 255) };
        }
        let large = fit(picture, 9);
        assert_eq!((large.width(), large.height()), (9, 9));
        let row: Vec<u8> = large.as_slice()[36..45].iter().map(|pixel| pixel.r).collect();
        assert_eq!((row[0], row[4], row[8]), (0, 100, 200));
        assert!(row.is_sorted());
    }

    #[test]
    fn corners_are_cut_and_the_rest_stays() {
        let mut picture = Picture::clone_from_slice(&[200_u8; 40 * 40 * 4], 40, 40);
        picture.make_mut_slice().iter_mut().for_each(|pixel| pixel.a = 255);
        round(&mut picture, 0.25);
        let alpha = |x: usize, y: usize| picture.as_slice()[y * 40 + x].a;
        assert_eq!([alpha(0, 0), alpha(39, 0), alpha(0, 39), alpha(39, 39)], [0; 4]);
        assert_eq!([alpha(20, 0), alpha(0, 20), alpha(10, 10), alpha(20, 20)], [255; 4]);
        assert_eq!(alpha(1, 5), alpha(38, 34));
    }
}
