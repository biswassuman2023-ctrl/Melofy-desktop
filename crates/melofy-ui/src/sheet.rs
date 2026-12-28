//! The component sheet of the demo program: every part in every state, in both appearances.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use melofy_api::{Library, Sort};
use slint::{Color, ComponentHandle, Image, ModelRc, VecModel};

use crate::collection::{colour, plate};
use crate::{
    ArtistLine, BandSpine, Columns, MenuLine, QueueLine, SheetWindow, SongLine, Spine, Swatch, Tile, Tokens, Tones, Ui,
    columns, text, worker,
};

#[derive(Clone, Debug, Default)]
pub struct SheetOptions {
    pub page: i32,
    pub light: bool,
    pub size: Option<(f32, f32)>,
    /// Writes a picture, then quits.
    pub snapshot: Option<PathBuf>,
}

impl SheetOptions {
    pub const PAGES: [&'static str; 8] =
        ["colours", "controls", "rows", "playlist", "add-to-playlist", "sound", "servers", "offline"];

    /// `--sheet PAGE [--appearance light] [--size 1280x860] [--snapshot FILE.png]`
    pub fn from_args(args: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut options = Self::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            let mut value = || args.next().ok_or(format!("{arg} needs a value"));
            match arg.as_str() {
                "--sheet" => {
                    let name = value()?;
                    let page = Self::PAGES.iter().position(|page| *page == name);
                    options.page = page.ok_or(format!("the sheet has the pages {}", Self::PAGES.join(" ")))? as i32;
                }
                "--appearance" => options.light = value()? == "light",
                "--snapshot" => options.snapshot = Some(value()?.into()),
                "--size" => {
                    let text = value()?;
                    let size = text.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
                    options.size = Some(size.ok_or("--size looks like 1280x860")?);
                }
                _ => {}
            }
        }
        Ok(options)
    }
}

/// Contrast between two colours, 1 to 21, as in WCAG 2.
pub fn contrast(a: Color, b: Color) -> f32 {
    let light = |c: Color| {
        let part = |v: u8| {
            let v = f32::from(v) / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * part(c.red()) + 0.7152 * part(c.green()) + 0.0722 * part(c.blue()) + 0.05
    };
    let (a, b) = (light(a), light(b));
    if a > b { a / b } else { b / a }
}

fn swatches(tones: &Tones) -> Vec<Swatch> {
    let pair = |name: &str, fill: Color, ink: Color| Swatch {
        name: name.into(),
        fill,
        ink,
        note: slint::format!("{:.1}", contrast(fill, ink)),
    };
    vec![
        pair("Text on ground", tones.ground, tones.ink),
        pair("Text on raised", tones.raised, tones.ink),
        pair("Text on raised 2", tones.raised2, tones.ink),
        pair("Quiet on ground", tones.ground, tones.muted),
        pair("Quiet on raised", tones.raised, tones.muted),
        pair("Quiet on raised 2", tones.raised2, tones.muted),
        pair("Accent on ground", tones.ground, tones.soft),
        pair("Accent on raised", tones.raised, tones.soft),
        pair("Accent on raised 2", tones.raised2, tones.soft),
        pair("Chosen", tones.select, tones.on_select),
    ]
}

fn list<T: Clone + 'static>(rows: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(rows))
}

fn fill(window: &SheetWindow, library: &dyn Library) {
    let ui = window.global::<Ui>();
    ui.set_keyboard(true);
    ui.set_tile_side(160.0);
    ui.set_cursor(-1);
    let show = Columns { number: true, ..columns::columns(melofy_api::Settings::default().song_columns, 520.0) };
    ui.set_columns(show);
    let albums = library.albums("", Sort::RecentlyAdded);
    let albums: Vec<_> = albums.iter().filter_map(|id| library.album(*id)).take(12).collect();
    let cover = |id| library.cover(id, 160).and_then(|c| worker::picture(&c)).map(Image::from_rgb8);
    // Line 3 plays, line 4 is chosen, as named beside them.
    let spine = |(at, a): (usize, &melofy_api::Album)| Spine {
        index: at as i32 + 100,
        y: 0.0,
        title: a.title.as_ref().into(),
        by: a.artist.as_ref().into(),
        year: text::number(a.year),
        fill: colour(a.spine),
        ink: colour(a.on_spine),
        playing: at == 3,
        selected: at == 4,
    };
    window.set_spines(list(albums.iter().skip(4).take(5).enumerate().map(spine).collect()));
    let tile = |at: usize, a: &melofy_api::Album, cover: Option<Image>, states: bool| Tile {
        index: at as i32 + 100,
        title: a.title.as_ref().into(),
        by: a.artist.as_ref().into(),
        fill: colour(a.spine),
        ink: colour(a.on_spine),
        has_cover: cover.is_some(),
        cover: cover.unwrap_or_default(),
        playing: states && at == 3,
        selected: states && at == 4,
        ..Tile::default()
    };
    let all = albums.iter().take(6).enumerate();
    window.set_tiles(list(all.map(|(at, a)| tile(at, a, cover(a.id).filter(|_| at < 5), true)).collect()));
    let some = albums.iter().skip(1).take(4).enumerate();
    window.set_covers(list(some.map(|(at, a)| tile(at, a, cover(a.id), false)).collect()));

    let songs = albums.get(1).map(|album| library.album_songs(album.id)).unwrap_or_default();
    let songs: Vec<_> = songs.iter().filter_map(|id| library.song(*id)).collect();
    let song = |(at, s): (usize, &melofy_api::Song)| SongLine {
        index: at as i32 + 100,
        number: text::number(s.track),
        title: s.title.as_ref().into(),
        artist: s.artist.as_ref().into(),
        album: s.album_title.as_ref().into(),
        time: text::clock(s.length).into(),
        playing: at == 3,
        selected: at == 4,
        ..SongLine::default()
    };
    window.set_songs(list(songs.iter().take(5).enumerate().map(song).collect()));
    let line = |(at, s): (usize, &melofy_api::Song)| QueueLine {
        id: slint::format!("{}", at),
        title: s.title.as_ref().into(),
        note: s.artist.as_ref().into(),
        time: text::clock(s.length).into(),
        playing: at == 3,
        ..QueueLine::default()
    };
    window.set_queue(list(songs.iter().take(4).enumerate().map(line).collect()));
    let artists = library.artists("");
    let artist = |(at, id): (usize, &melofy_api::ArtistId)| {
        let a = library.artist(*id)?;
        let note = text::count(a.albums as usize, "album", "albums").into();
        Some(ArtistLine { index: at as i32 + 100, y: 0.0, name: a.name.as_ref().into(), note })
    };
    window.set_artists(list(artists.iter().take(3).enumerate().filter_map(artist).collect()));
    let playlists = library.playlists("");
    let playlist = |(at, id): (usize, &melofy_api::PlaylistId)| {
        let l = library.playlist(*id)?;
        let (first, ink) = plate(l.bands.first());
        let band = |n: usize| l.bands.get(n).map_or(Color::from_rgb_u8(0x42, 0x1C, 0x37), |c| colour(*c));
        Some(BandSpine {
            index: at as i32 + 100,
            y: 0.0,
            title: l.title.as_ref().into(),
            note: text::count(l.songs as usize, "song", "songs").into(),
            bands: l.bands.len().clamp(1, 4) as i32,
            c1: first,
            c2: band(1),
            c3: band(2),
            c4: band(3),
            ink,
        })
    };
    window.set_playlists(list(playlists.iter().skip(1).take(3).enumerate().filter_map(playlist).collect()));
    let entry = |text: &str, keys: &str, checked, gap| MenuLine { text: text.into(), keys: keys.into(), checked, gap };
    ui.set_menu(list(vec![
        entry("Play", "Enter", false, false),
        entry("Play next", "", false, false),
        entry("Add to queue", "", false, false),
        entry("All by this artist", "", false, true),
        entry("By title", "", true, true),
    ]));
    ui.set_menu_cursor(1);
    ui.set_menu_x(8.0);
    ui.set_menu_y(8.0);
}

/// Opens the sheet and returns when it is closed.
pub fn run_sheet(library: Arc<dyn Library>, options: SheetOptions) -> crate::Result<()> {
    crate::choose_renderer(crate::Renderer::default(), options.snapshot.is_some())?;
    let window = SheetWindow::new()?;
    let (width, height) = options.size.unwrap_or((1280.0, 860.0));
    window.window().set_size(slint::LogicalSize::new(width, height));
    window.set_page(options.page);
    fill(&window, &*library);
    let look = {
        let window = window.as_weak();
        Rc::new(move |light: bool| {
            let Some(window) = window.upgrade() else { return };
            let tokens = window.global::<Tokens>();
            tokens.set_light(light);
            window.set_swatches(list(swatches(&tokens.get_room())));
        })
    };
    look(options.light);
    let change = look.clone();
    window.on_appearance(move |light| change(light));
    if let Some(path) = options.snapshot {
        let shown = window.as_weak();
        slint::Timer::single_shot(Duration::from_millis(900), move || {
            if let Some(window) = shown.upgrade()
                && let Err(error) = crate::driver::save_picture(window.window(), &path)
            {
                eprintln!("snapshot failed: {error}");
            }
            // Fails only if the loop has ended, which is what is wanted.
            let _ = slint::quit_event_loop();
        });
        window.show()?;
        slint::run_event_loop()?;
        return Ok(());
    }
    window.run()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrast_is_that_of_wcag() {
        let (black, white) = (Color::from_rgb_u8(0, 0, 0), Color::from_rgb_u8(255, 255, 255));
        assert!((contrast(black, white) - 21.0).abs() < 0.01);
        assert!((contrast(Color::from_rgb_u8(0x77, 0x77, 0x77), white) - 4.48).abs() < 0.01);
    }
}
