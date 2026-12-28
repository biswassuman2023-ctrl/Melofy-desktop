//! The Collection: which list is shown, the opened album, and the cursor.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use melofy_api::{AlbumId, ArtistId, Command, PlaylistId, SongId, Sort};
use slint::{SharedString, TimerMode};

use crate::app::App;
use crate::geometry::Geometry;
use crate::panel::Opened;
use crate::rows::Rows;
use crate::worker::{self, Ids, Job, ListKind};
use crate::{ArtistLine, BandSpine, SongLine, Spine, Ui, music, text};

/// Songs of an opened album above the list of its songs, and air below it.
const PANEL_HEAD: f32 = 74.0;
const PANEL_FOOT: f32 = 10.0;
const TRACK: f32 = 32.0;
const SPINE: f32 = 40.0;
/// Head of an artist or playlist: a way back, a 72 px name and one line.
const PAGE_HEAD: f32 = 148.0;
/// Prototype: an opened album shows its first songs only; longer ones belong in the song table.
pub const MAX_TRACKS: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Page {
    #[default]
    Albums,
    Songs,
    Artists,
    Playlists,
    Artist(ArtistId),
    Playlist(PlaylistId),
}

impl Page {
    fn number(self) -> i32 {
        match self {
            Page::Albums => 0,
            Page::Songs => 1,
            Page::Artists => 2,
            Page::Playlists => 3,
            Page::Artist(_) => 4,
            Page::Playlist(_) => 5,
        }
    }

    fn kind(self) -> ListKind {
        match self {
            Page::Albums | Page::Artist(_) => ListKind::Albums,
            Page::Songs | Page::Playlist(_) => ListKind::Songs,
            Page::Artists => ListKind::Artists,
            Page::Playlists => ListKind::Playlists,
        }
    }
}

pub struct CollectionState {
    pub page: Page,
    pub ids: Ids,
    pub filter: String,
    pub searching: bool,
    album_sort: Sort,
    song_sort: Sort,
    serial: u64,
    /// The list that was asked for replaces the same list, only newer.
    renewed: bool,
    /// Scroll position and cursor of the places that are not shown.
    kept: HashMap<Page, (f32, Option<usize>)>,
    pub geometry: Geometry,
    pub scroll: f32,
    pub view: (f32, f32),
    pub cursor: Option<usize>,
    pub track: Option<usize>,
    selected: Option<usize>,
    pub opened: Option<Opened>,
    spines: Rows<Spine>,
    songs: Rows<SongLine>,
    artists: Rows<ArtistLine>,
    playlists: Rows<BandSpine>,
}

impl Default for CollectionState {
    fn default() -> Self {
        Self {
            page: Page::default(),
            ids: Ids::Albums(Arc::new([])),
            filter: String::new(),
            searching: false,
            album_sort: Sort::default(),
            song_sort: Sort::default(),
            serial: 0,
            renewed: false,
            kept: HashMap::new(),
            geometry: Geometry::default(),
            scroll: 0.0,
            view: (0.0, 0.0),
            cursor: None,
            track: None,
            selected: None,
            opened: None,
            spines: Rows::new(),
            songs: Rows::new(),
            artists: Rows::new(),
            playlists: Rows::new(),
        }
    }
}

impl CollectionState {
    pub fn sort(&self) -> Sort {
        match self.page {
            Page::Songs => self.song_sort,
            _ => self.album_sort,
        }
    }

    pub fn album_at(&self, index: usize) -> Option<AlbumId> {
        if let Ids::Albums(ids) = &self.ids { ids.get(index).copied() } else { None }
    }

    pub fn song_at(&self, index: usize) -> Option<SongId> {
        if let Ids::Songs(ids) = &self.ids { ids.get(index).copied() } else { None }
    }

    pub fn track_at(&self, track: usize) -> Option<(AlbumId, SongId)> {
        let opened = self.opened.as_ref()?;
        Some((opened.album, *opened.songs.get(track)?))
    }

    pub fn cover_side(&self) -> f32 {
        // The list is 48 px narrower than the Collection, whose narrow form begins at 640.
        if self.view.0 < 592.0 { 132.0 } else { 244.0 }
    }

    pub fn panel_extra(&self, songs: usize) -> f32 {
        let tracks = PANEL_HEAD + songs.min(MAX_TRACKS) as f32 * TRACK + PANEL_FOOT;
        tracks.max(self.cover_side()) - SPINE
    }

    pub fn layout(&mut self) {
        let head = if matches!(self.page, Page::Artist(_) | Page::Playlist(_)) { PAGE_HEAD } else { 0.0 };
        let (row, gap) = match self.page.kind() {
            ListKind::Albums | ListKind::Playlists => (SPINE, 3.0),
            ListKind::Songs => (36.0, 0.0),
            ListKind::Artists => (44.0, 0.0),
        };
        let open = self.opened.as_ref().map(|opened| (opened.index, self.panel_extra(opened.songs.len())));
        self.geometry = Geometry { head, row, gap, count: self.ids.len(), open };
    }
}

impl App {
    pub fn wire_collection(self: &Rc<Self>, ui: &Ui) {
        let state = self.collection.borrow();
        ui.set_spines(state.spines.model());
        ui.set_songs(state.songs.model());
        ui.set_artists(state.artists.model());
        ui.set_playlists(state.playlists.model());
        ui.on_go(self.on(|app, place: i32| {
            app.go(match place {
                1 => Page::Songs,
                2 => Page::Artists,
                3 => Page::Playlists,
                _ => Page::Albums,
            })
        }));
        let back = self.on(|app, ()| app.go_back());
        ui.on_go_back(move || {
            back(());
        });
        let sort = self.on(|app, ()| app.cycle_sort());
        ui.on_cycle_sort(move || sort(()));
        let viewport = self.on(|app, view: (f32, f32)| app.list_resized(view));
        ui.on_list_viewport(move |width, height| viewport((width, height)));
        ui.on_list_scrolled(self.on(|app, y: f32| {
            app.collection.borrow_mut().scroll = -y;
            app.show_rows(false);
        }));
        ui.on_rail_to(self.on(|app, at: f32| app.rail_to(at)));
        ui.on_row_click(self.on(|app, index: i32| app.row_click(index as usize)));
        ui.on_row_play(self.on(|app, index: i32| app.row_play(index as usize)));
        ui.on_track_click(self.on(|app, track: i32| {
            let index = app.collection.borrow().opened.as_ref().map(|opened| opened.index);
            app.set_cursor(index, Some(track as usize), false);
        }));
        ui.on_track_play(self.on(|app, track: i32| app.track_play(track as usize)));
        let close = self.on(|app, ()| app.close_album(true));
        ui.on_panel_close(move || close(()));
        let queue = self.on(|app, ()| {
            let songs = app.collection.borrow().opened.as_ref().map(|opened| opened.songs.clone());
            app.add_to_queue(&songs.unwrap_or_default());
        });
        ui.on_panel_queue(move || queue(()));
        let play = self.on(|app, ()| app.play_page());
        ui.on_play_page(move || play(()));
        ui.on_query_edited(self.on(|app, query: SharedString| {
            app.collection.borrow_mut().filter = query.trim().to_string();
            app.load_list(false);
        }));
    }

    // ---- Which list ----------------------------------------------------------------------------

    pub fn go(self: &Rc<Self>, page: Page) {
        {
            let mut state = self.collection.borrow_mut();
            if state.page != page && state.filter.is_empty() {
                let (old, kept) = (state.page, (state.scroll, state.cursor));
                state.kept.insert(old, kept);
            }
            state.page = page;
            state.filter.clear();
            state.searching = false;
            state.selected = None;
        }
        self.drop_panels();
        self.ui().set_searching(false);
        self.ui().set_query(SharedString::new());
        self.load_list(true);
    }

    pub fn go_back(self: &Rc<Self>) -> bool {
        let page = self.collection.borrow().page;
        match page {
            Page::Artist(_) => self.go(Page::Artists),
            Page::Playlist(_) => self.go(Page::Playlists),
            _ => return false,
        }
        true
    }

    fn cycle_sort(self: &Rc<Self>) {
        let mut state = self.collection.borrow_mut();
        let next = match state.sort() {
            Sort::RecentlyAdded => Sort::Title,
            Sort::Title => Sort::Artist,
            Sort::Artist => Sort::Year,
            Sort::Year => Sort::RecentlyAdded,
        };
        match state.page {
            Page::Songs => state.song_sort = next,
            _ => state.album_sort = next,
        }
        drop(state);
        self.load_list(false);
    }

    /// Asks for the list of the current place. Filtering runs on the worker, because it looks at
    /// every title; whole lists are ready at once, so that a place never appears empty first.
    pub fn load_list(self: &Rc<Self>, keep_place: bool) {
        let mut state = self.collection.borrow_mut();
        state.serial += 1;
        state.renewed = false;
        let (serial, page, sort, filter) = (state.serial, state.page, state.sort(), state.filter.clone());
        drop(state);
        if !filter.is_empty() && !matches!(page, Page::Artist(_) | Page::Playlist(_)) {
            return self.work(Job::List { serial, kind: page.kind(), filter, sort });
        }
        self.show_list(self.whole_list(page, sort), keep_place);
    }

    pub fn list_arrived(self: &Rc<Self>, serial: u64, ids: Ids) {
        if self.collection.borrow().serial == serial {
            if self.collection.borrow().renewed {
                self.renew_list(ids);
            } else {
                self.show_list(ids, false);
            }
        }
    }

    /// The library has changed. The same list comes again, and the place in it stays.
    pub fn reload_list(self: &Rc<Self>) {
        let mut state = self.collection.borrow_mut();
        let (page, sort, filter) = (state.page, state.sort(), state.filter.clone());
        if !filter.is_empty() && !matches!(page, Page::Artist(_) | Page::Playlist(_)) {
            state.serial += 1;
            state.renewed = true;
            let serial = state.serial;
            drop(state);
            return self.work(Job::List { serial, kind: page.kind(), filter, sort });
        }
        drop(state);
        self.renew_list(self.whole_list(page, sort));
    }

    fn renew_list(self: &Rc<Self>, ids: Ids) {
        let (scroll, closed) = {
            let mut state = self.collection.borrow_mut();
            let old = std::mem::replace(&mut state.ids, ids);
            state.cursor = state.cursor.and_then(|at| old.find_in(at, &state.ids));
            state.selected = state.selected.and_then(|at| old.find_in(at, &state.ids));
            let open = state.opened.as_ref().map(|opened| old.find_in(opened.index, &state.ids));
            if let (Some(Some(index)), Some(opened)) = (open, state.opened.as_mut()) {
                opened.index = index;
                opened.songs = self.library.album_songs(opened.album);
            }
            state.layout();
            state.scroll = state.scroll.min(state.geometry.max_scroll(state.view.1));
            (state.scroll, open == Some(None))
        };
        if closed {
            self.drop_panels();
            self.collection.borrow_mut().layout();
        }
        self.describe();
        self.scroll_to(scroll, false);
        self.show_rows(true);
        self.refresh_panel();
        self.show_cursor();
        self.show_rail();
    }

    fn whole_list(&self, page: Page, sort: Sort) -> Ids {
        match page {
            Page::Artist(artist) => Ids::Albums(self.library.artist_albums(artist)),
            Page::Playlist(playlist) => Ids::Songs(self.library.playlist_songs(playlist)),
            _ => worker::list(&*self.library, page.kind(), "", sort),
        }
    }

    fn show_list(self: &Rc<Self>, ids: Ids, keep_place: bool) {
        self.drop_panels();
        let scroll = {
            let mut state = self.collection.borrow_mut();
            state.ids = ids;
            state.selected = None;
            let kept = state.kept.get(&state.page).copied().filter(|_| keep_place).unwrap_or_default();
            state.cursor = kept.1.filter(|cursor| *cursor < state.ids.len());
            state.track = None;
            state.layout();
            state.scroll = kept.0.min(state.geometry.max_scroll(state.view.1));
            state.scroll
        };
        self.describe();
        self.scroll_to(scroll, false);
        self.show_rows(true);
        self.show_cursor();
        self.show_rail();
    }

    /// For the driver: the first start without any music.
    pub fn show_empty(self: &Rc<Self>) {
        self.show_list(Ids::Albums(Arc::new([])), false);
    }

    /// Texts around the list.
    pub fn describe(&self) {
        let state = self.collection.borrow();
        let page = state.page;
        let status = self.library.status();
        let status = status.as_ref();
        let ui = self.ui();
        let number = state.ids.len();
        let count = match state.ids {
            Ids::Albums(_) => music::counted(number, "album", "albums", status),
            Ids::Songs(_) => music::counted(number, "song", "songs", status),
            Ids::Artists(_) => music::counted(number, "artist", "artists", status),
            Ids::Playlists(_) => text::count(number, "playlist", "playlists"),
        };
        let (title, back) = match page {
            Page::Artist(id) => (self.library.artist(id).map(|artist| artist.name), "All artists"),
            Page::Playlist(id) => (self.library.playlist(id).map(|list| list.title), "All playlists"),
            _ => (None, ""),
        };
        let title = title.unwrap_or_default();
        ui.set_place(page.number());
        ui.set_back_text(back.into());
        ui.set_page_note(if title.is_empty() { "".into() } else { count.as_str().into() });
        ui.set_count_text(count.into());
        ui.set_page_title(title.as_ref().into());
        ui.set_sort_text(if matches!(page, Page::Albums | Page::Songs) {
            text::sort(state.sort()).into()
        } else {
            "".into()
        });
        ui.set_head_height(state.geometry.head);
        ui.set_list_height(state.geometry.total());
        ui.set_row_count(number as i32);
        let (empty, hint, action): (String, String, &str) = match (number, page, state.filter.as_str()) {
            (1.., _, _) => Default::default(),
            (_, _, filter) if !filter.is_empty() => {
                (format!("Nothing called {filter}"), "Try fewer letters, or look in another place.".into(), "")
            }
            (_, Page::Playlists, _) => ("No playlists yet".into(), "They come with a later version.".into(), ""),
            (_, Page::Playlist(_), _) => ("Room for songs".into(), "Nothing is in this playlist yet.".into(), ""),
            _ => {
                let nothing = music::nothing(status);
                (nothing.title.into(), nothing.hint, nothing.action)
            }
        };
        ui.set_empty_title(empty.into());
        ui.set_empty_text(hint.into());
        ui.set_empty_action(action.into());
    }

    // ---- Rows ----------------------------------------------------------------------------------

    fn list_resized(self: &Rc<Self>, view: (f32, f32)) {
        let mut state = self.collection.borrow_mut();
        if state.view == view {
            return;
        }
        state.view = view;
        state.layout();
        let total = state.geometry.total();
        drop(state);
        self.ui().set_list_height(total);
        self.refresh_panel();
        self.show_rows(false);
        self.show_rail();
    }

    pub fn show_rows(&self, fresh: bool) {
        let state = self.collection.borrow();
        let g = state.geometry;
        let range = g.visible(state.scroll, state.view.1);
        let playing = (self.playing_song(), self.playing_album());
        let kind = state.page.kind();
        let on_artist = matches!(state.page, Page::Artist(_));
        let unless = |wanted: ListKind, clear: &dyn Fn()| {
            if kind != wanted {
                clear()
            }
        };
        unless(ListKind::Albums, &|| state.spines.clear());
        unless(ListKind::Songs, &|| state.songs.clear());
        unless(ListKind::Artists, &|| state.artists.clear());
        unless(ListKind::Playlists, &|| state.playlists.clear());
        match &state.ids {
            Ids::Albums(ids) => state.spines.show(range, fresh, |index| {
                let album = self.library.album(ids[index])?;
                Some(Spine {
                    index: index as i32,
                    y: g.base_y(index),
                    title: album.title.as_ref().into(),
                    by: if on_artist {
                        text::count(album.songs as usize, "song", "songs").into()
                    } else {
                        album.artist.as_ref().into()
                    },
                    year: text::number(album.year),
                    fill: colour(album.spine),
                    ink: colour(album.on_spine),
                    playing: playing.1 == Some(album.id),
                })
            }),
            Ids::Songs(ids) => state.songs.show(range, fresh, |index| {
                let song = self.library.song(ids[index])?;
                Some(SongLine {
                    index: index as i32,
                    y: g.base_y(index),
                    number: text::number(song.track),
                    title: song.title.as_ref().into(),
                    artist: song.artist.as_ref().into(),
                    album: song.album_title.as_ref().into(),
                    time: text::clock(song.length).into(),
                    playing: playing.0 == Some(song.id),
                    silent: !song.playable,
                })
            }),
            Ids::Artists(ids) => state.artists.show(range, fresh, |index| {
                let artist = self.library.artist(ids[index])?;
                Some(ArtistLine {
                    index: index as i32,
                    y: g.base_y(index),
                    name: artist.name.as_ref().into(),
                    note: text::count(artist.albums as usize, "album", "albums").into(),
                })
            }),
            Ids::Playlists(ids) => state.playlists.show(range, fresh, |index| {
                let list = self.library.playlist(ids[index])?;
                let band = |number: usize| {
                    list.bands.get(number).map_or(slint::Color::from_rgb_u8(0x42, 0x1C, 0x37), |c| colour(*c))
                };
                Some(BandSpine {
                    index: index as i32,
                    y: g.base_y(index),
                    title: list.title.as_ref().into(),
                    note: text::count(list.songs as usize, "song", "songs").into(),
                    bands: list.bands.len().clamp(1, 4) as i32,
                    c1: band(0),
                    c2: band(1),
                    c3: band(2),
                    c4: band(3),
                    ink: ink_on(band(0)),
                })
            }),
        }
    }

    /// After a change of song: marks in the rows and in the opened album.
    pub fn mark_playing(self: &Rc<Self>) {
        self.show_rows(true);
        self.refresh_panel();
    }

    /// Moves the list. Jumps show their rows before the next frame; only short ways glide.
    pub fn scroll_to(self: &Rc<Self>, scroll: f32, glide: bool) {
        let ui = self.ui();
        let glide = glide && !self.reduced.get();
        if !glide {
            self.collection.borrow_mut().scroll = scroll;
            self.show_rows(false);
        }
        ui.set_gliding(glide);
        ui.set_scroll_target(-scroll);
        ui.set_scroll_serial(ui.get_scroll_serial() + 1);
        if glide {
            let done = self.on(|app, ()| app.ui().set_gliding(false));
            self.timers.glide.start(TimerMode::SingleShot, Duration::from_millis(260), move || done(()));
        }
    }

    // ---- Clicks --------------------------------------------------------------------------------

    pub fn row_click(self: &Rc<Self>, index: usize) {
        let page = self.collection.borrow().page;
        self.set_cursor(Some(index), None, false);
        match page.kind() {
            ListKind::Albums => self.toggle_album(index),
            ListKind::Songs => {
                self.collection.borrow_mut().selected = Some(index);
                self.ui().set_selected(index as i32);
            }
            ListKind::Artists => self.open_page(index),
            ListKind::Playlists => self.open_page(index),
        }
    }

    fn open_page(self: &Rc<Self>, index: usize) {
        let page = match &self.collection.borrow().ids {
            Ids::Artists(ids) => ids.get(index).map(|id| Page::Artist(*id)),
            Ids::Playlists(ids) => ids.get(index).map(|id| Page::Playlist(*id)),
            _ => None,
        };
        if let Some(page) = page {
            self.go(page);
        }
    }

    pub fn row_play(self: &Rc<Self>, index: usize) {
        let state = self.collection.borrow();
        let page = state.page;
        if let Some(album) = state.album_at(index) {
            drop(state);
            return self.play_album(index, album, None);
        }
        if let Some(song) = state.song_at(index) {
            drop(state);
            return match page {
                Page::Playlist(playlist) if index == 0 => self.send(Command::PlayPlaylist { playlist }),
                // Prototype: the command language has no "playlist from this song" yet.
                Page::Playlist(_) => self.send(Command::PlaySong(song)),
                _ => match self.library.song(song) {
                    // From the table, music goes on with the rest of the album.
                    Some(details) => self.send(Command::PlayAlbum { album: details.album, from: Some(song) }),
                    None => self.send(Command::PlaySong(song)),
                },
            };
        }
        match &state.ids {
            Ids::Playlists(ids) => {
                if let Some(playlist) = ids.get(index).copied() {
                    self.send(Command::PlayPlaylist { playlist });
                }
            }
            Ids::Artists(ids) => {
                let first = ids.get(index).and_then(|id| self.library.artist_albums(*id).first().copied());
                if let Some(album) = first {
                    self.send(Command::PlayAlbum { album, from: None });
                }
            }
            _ => {}
        }
    }

    pub fn track_play(self: &Rc<Self>, track: usize) {
        let state = self.collection.borrow();
        let Some((album, song)) = state.track_at(track) else { return };
        let index = state.opened.as_ref().map_or(0, |opened| opened.index);
        drop(state);
        self.play_album(index, album, Some(song));
    }

    /// Plays, and lets the cover start its way where the album stands.
    fn play_album(&self, index: usize, album: AlbumId, from: Option<SongId>) {
        let state = self.collection.borrow();
        let open = state.opened.as_ref().is_some_and(|opened| opened.album == album);
        let side = if open { state.cover_side() } else { SPINE };
        let y = self.window.get_list_y() + state.geometry.y(index) - state.scroll;
        drop(state);
        self.fly_from(album, [self.window.get_list_x(), y, side]);
        self.send(Command::PlayAlbum { album, from });
    }

    fn play_page(self: &Rc<Self>) {
        let page = self.collection.borrow().page;
        match page {
            Page::Playlist(playlist) => self.send(Command::PlayPlaylist { playlist }),
            _ => self.row_play(0),
        }
    }

    pub fn add_to_queue(self: &Rc<Self>, songs: &[SongId]) {
        for song in songs {
            self.send(Command::AddToQueue(*song));
        }
        if !songs.is_empty() {
            self.say(format!("{} added to the queue.", text::count(songs.len(), "song", "songs")));
        }
    }

    // ---- The cursor ----------------------------------------------------------------------------

    /// Moves the one tab stop of the list. With `reveal`, the row is scrolled into view.
    pub fn set_cursor(self: &Rc<Self>, index: Option<usize>, track: Option<usize>, reveal: bool) {
        let scroll = {
            let mut state = self.collection.borrow_mut();
            let count = state.ids.len();
            state.cursor = index.filter(|index| *index < count);
            state.track = track.filter(|_| state.cursor.is_some());
            let g = state.geometry;
            state
                .cursor
                .map(|index| {
                    let (top, height) = match state.track {
                        Some(track) => (g.y(index) + PANEL_HEAD + track as f32 * TRACK, TRACK),
                        // The head of an opened album stays in view together with its first songs.
                        None => (g.y(index), g.row),
                    };
                    g.reveal(state.scroll, state.view.1, top, height)
                })
                .filter(|to| reveal && *to != state.scroll)
        };
        if let Some(scroll) = scroll {
            self.scroll_to(scroll, false);
        }
        self.show_cursor();
    }

    fn show_cursor(&self) {
        let state = self.collection.borrow();
        let ui = self.ui();
        ui.set_cursor(state.cursor.map_or(-1, |index| index as i32));
        ui.set_track_cursor(state.track.map_or(-1, |track| track as i32));
        ui.set_selected(state.selected.map_or(-1, |index| index as i32));
    }

    pub fn move_selection(&self, index: usize) {
        let mut state = self.collection.borrow_mut();
        if matches!(state.ids, Ids::Songs(_)) {
            state.selected = Some(index);
            self.ui().set_selected(index as i32);
        }
    }

    /// Number of songs of the opened album, if the cursor is on it.
    pub fn tracks_at_cursor(&self) -> Option<usize> {
        let state = self.collection.borrow();
        let opened = state.opened.as_ref()?;
        (Some(opened.index) == state.cursor).then(|| opened.songs.len().min(MAX_TRACKS))
    }

    pub fn page_rows(&self) -> usize {
        let state = self.collection.borrow();
        ((state.view.1 / state.geometry.pitch().max(1.0)) as usize).saturating_sub(1).max(1)
    }
}

fn colour(rgb: melofy_api::Rgb) -> slint::Color {
    slint::Color::from_rgb_u8(rgb.0, rgb.1, rgb.2)
}

/// Off-white or plum, whichever can be read better. The limit is the luminance at which both
/// have the same contrast: sqrt((0.91 + 0.05) * (0.010 + 0.05)) - 0.05 = 0.19.
fn ink_on(fill: slint::Color) -> slint::Color {
    let part = |value: u8| (value as f32 / 255.0).powf(2.2);
    let light = 0.2126 * part(fill.red()) + 0.7152 * part(fill.green()) + 0.0722 * part(fill.blue());
    if light > 0.19 { slint::Color::from_rgb_u8(0x27, 0x0D, 0x20) } else { slint::Color::from_rgb_u8(0xFF, 0xF0, 0xF6) }
}

macro_rules! row_data {
    ($($row:ty),*) => {$(
        impl crate::rows::RowData for $row {
            fn unused() -> Self {
                Self { index: -1, y: -1000.0, ..Self::default() }
            }
            fn index(&self) -> i32 {
                self.index
            }
        }
    )*};
}
row_data!(Spine, SongLine, ArtistLine, BandSpine);
