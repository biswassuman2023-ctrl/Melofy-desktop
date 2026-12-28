//! Covers in the grid: a thread of their own that always serves the newest wish, and a small
//! store of pictures.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};

use melofy_api::{AlbumId, Library};
use slint::{Image, Rgb8Pixel, SharedPixelBuffer};

use crate::app::{App, post};
use crate::worker;

/// Three screens of tiles on a large display at 200 % fit into this.
const MOST_BYTES: usize = 32 * 1024 * 1024;

/// Covers that are needed now, in the order of their places.
pub struct Wish {
    albums: Vec<AlbumId>,
    side: u32,
}

struct Kept {
    /// `None`: the album has no cover.
    image: Option<Image>,
    bytes: usize,
    used: u64,
}

pub struct TileState {
    wishes: Sender<Wish>,
    side: u32,
    asked: Vec<AlbumId>,
    kept: HashMap<AlbumId, Kept>,
    bytes: usize,
    clock: u64,
}

impl TileState {
    pub fn start(library: Arc<dyn Library>) -> std::io::Result<Self> {
        let (wishes, inbox) = channel::<Wish>();
        std::thread::Builder::new().name("melofy-ui-tiles".into()).spawn(move || {
            while let Ok(mut wish) = inbox.recv() {
                let mut at = 0;
                loop {
                    // Fast scrolling leaves wishes nobody waits for any more.
                    if let Some(newer) = inbox.try_iter().last() {
                        (wish, at) = (newer, 0);
                    }
                    let Some(album) = wish.albums.get(at).copied() else { break };
                    at += 1;
                    let side = wish.side;
                    let picture = library.cover(album, side).and_then(|cover| worker::picture(&cover));
                    post(move |app| app.tile_arrived(album, side, picture));
                }
            }
        })?;
        Ok(Self { wishes, side: 0, asked: Vec::new(), kept: HashMap::new(), bytes: 0, clock: 0 })
    }

    /// The picture of an album, if it is there. `None` inside: there is none.
    pub fn get(&mut self, album: AlbumId) -> Option<Option<Image>> {
        self.clock += 1;
        let kept = self.kept.get_mut(&album)?;
        kept.used = self.clock;
        Some(kept.image.clone())
    }

    pub fn set_side(&mut self, side: u32) {
        if self.side != side {
            self.kept.clear();
            self.asked.clear();
            self.bytes = 0;
            self.side = side;
        }
    }

    pub fn ask(&mut self, albums: Vec<AlbumId>) {
        if !albums.is_empty() && self.asked != albums {
            self.asked = albums.clone();
            // The thread ends only together with this sender.
            let _ = self.wishes.send(Wish { albums, side: self.side });
        }
    }

    /// The library has changed: an album without a cover may have one now.
    pub fn look_again(&mut self) {
        self.kept.retain(|_, kept| kept.image.is_some());
        self.asked.clear();
    }

    fn keep(&mut self, album: AlbumId, image: Option<Image>, bytes: usize) {
        self.clock += 1;
        if let Some(old) = self.kept.insert(album, Kept { image, bytes, used: self.clock }) {
            self.bytes -= old.bytes;
        }
        self.bytes += bytes;
        while self.bytes > MOST_BYTES {
            let Some(oldest) = self.kept.iter().min_by_key(|(_, kept)| kept.used).map(|(id, _)| *id) else { break };
            if let Some(gone) = self.kept.remove(&oldest) {
                self.bytes -= gone.bytes;
            }
        }
    }
}

impl App {
    fn tile_arrived(self: &Rc<Self>, album: AlbumId, side: u32, picture: Option<SharedPixelBuffer<Rgb8Pixel>>) {
        {
            let mut tiles = self.tiles.borrow_mut();
            if tiles.side != side {
                return;
            }
            let bytes = picture.as_ref().map_or(0, |p| p.as_bytes().len());
            tiles.keep(album, picture.map(Image::from_rgb8), bytes);
        }
        self.tile_changed(album);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_oldest_pictures_go_first() {
        let (wishes, _) = channel();
        let mut tiles = TileState { wishes, side: 0, asked: vec![], kept: HashMap::new(), bytes: 0, clock: 0 };
        for id in 0..5 {
            tiles.keep(AlbumId(id), None, MOST_BYTES / 4);
            tiles.get(AlbumId(0));
        }
        assert!(tiles.bytes <= MOST_BYTES);
        assert!(tiles.get(AlbumId(0)).is_some() && tiles.get(AlbumId(1)).is_none() && tiles.get(AlbumId(4)).is_some());
        tiles.keep(AlbumId(4), None, 0);
        assert_eq!(tiles.bytes, MOST_BYTES / 4 * 3);
    }
}
