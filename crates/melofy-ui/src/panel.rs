//! One album opened in place, between its neighbours.

use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use melofy_api::{AlbumId, SongId};
use slint::{Image, TimerMode, VecModel};

use crate::app::App;
use crate::collection::MAX_TRACKS;
use crate::covers::cached_panel;
use crate::{Panel, Track, text};

pub struct Opened {
    pub index: usize,
    pub album: AlbumId,
    pub songs: Arc<[SongId]>,
    tracks: Rc<VecModel<Track>>,
    at: Instant,
    /// Two panels take turns, so that one can close while the other opens.
    in_b: bool,
}

impl App {
    pub fn toggle_album(self: &Rc<Self>, index: usize) {
        if self.collection.borrow().opened.as_ref().is_some_and(|opened| opened.index == index) {
            self.close_album(true);
        } else {
            self.open_album(index);
        }
    }

    pub fn open_album(self: &Rc<Self>, index: usize) {
        let Some(album) = self.collection.borrow().album_at(index) else { return };
        let songs = self.library.album_songs(album);
        let closing = self.close_slot();
        let scroll = {
            let mut state = self.collection.borrow_mut();
            let in_b = closing.is_some_and(|(_, _, was_in_b)| !was_in_b);
            state.opened = Some(Opened { index, album, songs, tracks: Rc::default(), at: Instant::now(), in_b });
            state.layout();
            // An album that closes above would pull the clicked spine away from the pointer.
            let row = |index| state.geometry.row_of(index);
            let pulled = closing.filter(|(old, _, _)| row(*old) < row(index)).map_or(0.0, |(_, extra, _)| extra);
            let g = state.geometry;
            g.reveal(state.scroll - pulled, state.view.1, g.y(index), g.height_of(index))
        };
        let side = self.collection.borrow().cover_side();
        self.ask_panel_cover(album, side);
        self.refresh_panel();
        self.ui().set_list_height(self.collection.borrow().geometry.total());
        self.scroll_to(scroll, true);
        self.show_rows(false);
    }

    /// `by_click`: the second half of a double click must not close what the first half opened.
    pub fn close_album(self: &Rc<Self>, by_click: bool) {
        let fresh =
            self.collection.borrow().opened.as_ref().is_some_and(|o| o.at.elapsed() < Duration::from_millis(500));
        if by_click && fresh {
            return;
        }
        let Some((index, _, _)) = self.close_slot() else { return };
        let scroll = {
            let mut state = self.collection.borrow_mut();
            state.layout();
            let g = state.geometry;
            g.reveal(state.scroll, state.view.1, g.y(index), g.row)
        };
        self.ui().set_list_height(self.collection.borrow().geometry.total());
        self.scroll_to(scroll, true);
        self.show_rows(false);
        self.set_cursor(Some(index), None, false);
    }

    /// Lets the opened panel shrink and forgets it. Returns index, height and slot.
    fn close_slot(self: &Rc<Self>) -> Option<(usize, f32, bool)> {
        let opened = self.collection.borrow_mut().opened.take()?;
        let extra = self.collection.borrow().panel_extra(opened.songs.len());
        let ui = self.ui();
        let mut panel = if opened.in_b { ui.get_panel_b() } else { ui.get_panel_a() };
        panel.extra = 0.0;
        if opened.in_b {
            ui.set_panel_b(panel)
        } else {
            ui.set_panel_a(panel)
        }
        let clear = self.on(move |app, ()| {
            let ui = app.ui();
            let used = app.collection.borrow().opened.as_ref().map(|o| o.in_b);
            if used != Some(false) {
                ui.set_panel_a(no_panel());
            }
            if used != Some(true) {
                ui.set_panel_b(no_panel());
            }
        });
        self.timers.panel.start(TimerMode::SingleShot, Duration::from_millis(260), move || clear(()));
        Some((opened.index, extra, opened.in_b))
    }

    pub fn drop_panels(&self) {
        self.collection.borrow_mut().opened = None;
        self.timers.panel.stop();
        self.ui().set_panel_a(no_panel());
        self.ui().set_panel_b(no_panel());
    }

    /// Writes the opened album into its panel.
    pub fn refresh_panel(&self) {
        let state = self.collection.borrow();
        let Some(opened) = &state.opened else { return };
        let Some(album) = self.library.album(opened.album) else { return };
        let playing = self.playing_song();
        let tracks = opened.songs.iter().take(MAX_TRACKS).filter_map(|id| self.library.song(*id)).map(|song| Track {
            number: text::number(song.track),
            title: song.title.as_ref().into(),
            time: text::clock(song.length).into(),
            playing: playing == Some(song.id),
            silent: !song.playable,
        });
        opened.tracks.set_vec(tracks.collect::<Vec<_>>());
        let g = state.geometry;
        let tiled = g.columns > 1;
        let cover = cached_panel(&self.covers.borrow(), album.id);
        let panel = Panel {
            index: opened.index as i32,
            row: g.row_of(opened.index) as i32,
            y: g.base_y(opened.index) + state.panel_top(opened.index) - g.y(opened.index),
            base: if tiled { 0.0 } else { g.row },
            foot: if tiled { g.gap } else { 0.0 },
            extra: state.panel_extra(opened.songs.len()),
            title: album.title.as_ref().into(),
            by: match album.year {
                0 => album.artist.as_ref().into(),
                year => slint::format!("{}, {}", album.artist, year),
            },
            tracks: opened.tracks.clone().into(),
            has_cover: cover.is_some(),
            cover: cover.unwrap_or_default(),
            playing: self.playing_album() == Some(album.id),
        };
        if opened.in_b { self.ui().set_panel_b(panel) } else { self.ui().set_panel_a(panel) }
    }

    pub fn panel_cover(&self, album: AlbumId, image: Image) {
        let Some(in_b) = self.collection.borrow().opened.as_ref().filter(|o| o.album == album).map(|o| o.in_b) else {
            return;
        };
        let ui = self.ui();
        let mut panel = if in_b { ui.get_panel_b() } else { ui.get_panel_a() };
        (panel.cover, panel.has_cover) = (image, true);
        if in_b { ui.set_panel_b(panel) } else { ui.set_panel_a(panel) }
    }
}

fn no_panel() -> Panel {
    Panel { index: -1, ..Panel::default() }
}
