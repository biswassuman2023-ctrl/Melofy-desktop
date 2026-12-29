//! The page: which list is shown, the opened album, and the cursor.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use melofy_api::{AlbumId, ArtistId, Command, ListState, Playlist, PlaylistId, Settings, SongId, Sort};
use slint::{Model, TimerMode, VecModel};

use crate::app::App;
use crate::art::{Art, Asker, Size, THUMB};
use crate::geometry::Geometry;
use crate::panel::Opened;
use crate::rows::Rows;
use crate::selection::Selection;
use crate::visits::Visits;
use crate::worker::{self, Ids, Job, ListKind};
use crate::{ArtistLine, Card, Shelf, SongLine, Tile, Ui, music, text};

/// Smallest side of a cover in the grid, the space around it, and the two lines below it.
const TILE: f32 = 148.0;
pub const TILE_GAP: f32 = 20.0;
const TILE_TEXT: f32 = 50.0;
/// Name of a shelf on the front page, and air at its foot.
const SHELF_HEAD: f32 = 44.0;
const SHELF_FOOT: f32 = 6.0;
/// Songs on a shelf that lie below each other.
const SHELF_SONGS: usize = 3;
/// Songs of an opened album: what lies above and below them.
const PANEL_HEAD: f32 = 74.0;
const PANEL_FOOT: f32 = 10.0;
const TRACK: f32 = 32.0;
/// Head of an artist or playlist with its picture, large and small. The window tells them apart by
/// the height: below 160 it is the small one.
const PAGE_HEAD: f32 = 204.0;
const PAGE_HEAD_SMALL: f32 = 140.0;
/// The greeting of the front page.
const HOME_HEAD: f32 = 68.0;
/// Below this width of the list, everything is a little smaller.
const NARROW: f32 = 592.0;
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
    Settings,
    /// The front page of the online service.
    Online,
}

impl Page {
    fn number(self) -> i32 {
        match self {
            Page::Albums => 0,
            Page::Songs => 1,
            Page::Artists => 2,
            Page::Playlists => 3,
            Page::Artist(_) => 4,
            // The lists of the online service belong to its own place.
            Page::Playlist(list) => {
                if list.is_online() {
                    9
                } else {
                    5
                }
            }
            Page::Settings => 6,
            Page::Online => 7,
        }
    }

    /// What a list narrowed by name holds here.
    fn kind(self) -> ListKind {
        match self {
            Page::Albums | Page::Artist(_) | Page::Settings => ListKind::Albums,
            Page::Songs | Page::Playlist(_) => ListKind::Songs,
            Page::Artists => ListKind::Artists,
            Page::Playlists | Page::Online => ListKind::Playlists,
        }
    }

    /// Only these four can be narrowed by name.
    fn is_whole(self) -> bool {
        matches!(self, Page::Albums | Page::Songs | Page::Artists | Page::Playlists)
    }
}

pub struct CollectionState {
    pub page: Page,
    pub ids: Ids,
    pub filter: String,
    /// The part of the library that "Library" leads to: the last one that was open.
    pub library: Page,
    album_sort: Sort,
    song_sort: Sort,
    serial: u64,
    /// The list that was asked for replaces the same list, only newer.
    renewed: bool,
    pub visits: Visits,
    pub geometry: Geometry,
    pub scroll: f32,
    /// Where the list was when it was left, until the height of this page is known.
    returning: Option<f32>,
    pub view: (f32, f32),
    pub cursor: Option<usize>,
    pub track: Option<usize>,
    pub selection: Selection,
    pub opened: Option<Opened>,
    tiles: Rows<Tile>,
    songs: Rows<SongLine>,
    artists: Rows<ArtistLine>,
    shelves: Rows<Shelf>,
    /// What lies on the shelves that can be seen. A shelf keeps its model, so that its cards keep the
    /// focus when something about them changes.
    cards: RefCell<HashMap<PlaylistId, Rc<VecModel<Card>>>>,
    /// Played last, as it was when the front page opened: it does not move under the pointer.
    recent: Vec<SongId>,
    recent_cards: Rc<VecModel<Card>>,
}

/// The row of what was played last, in place of the number of a shelf.
pub const RECENT: usize = usize::MAX;

impl Default for CollectionState {
    fn default() -> Self {
        Self {
            page: Page::default(),
            ids: Ids::Albums(Arc::new([])),
            filter: String::new(),
            library: Page::Albums,
            album_sort: Sort::default(),
            song_sort: Sort::default(),
            serial: 0,
            renewed: false,
            visits: Visits::default(),
            geometry: Geometry::default(),
            scroll: 0.0,
            returning: None,
            view: (0.0, 0.0),
            cursor: None,
            track: None,
            selection: Selection::default(),
            opened: None,
            tiles: Rows::new(),
            songs: Rows::new(),
            artists: Rows::new(),
            shelves: Rows::new(),
            cards: RefCell::default(),
            recent: Vec::new(),
            recent_cards: Rc::default(),
        }
    }
}

impl CollectionState {
    pub fn playlist_at(&self, index: usize) -> Option<PlaylistId> {
        if let Ids::Playlists(ids) = &self.ids { ids.get(index).copied() } else { None }
    }

    pub fn follow(&mut self, settings: &Settings) {
        self.album_sort = settings.album_sort;
        self.song_sort = settings.song_sort;
    }

    /// The front page shows a part of each of its lists.
    fn shelved(&self) -> bool {
        self.page == Page::Online && self.ids.kind() == ListKind::Playlists
    }

    fn tiled(&self) -> bool {
        matches!(self.ids.kind(), ListKind::Albums | ListKind::Playlists) && !self.shelved()
    }

    fn tile_columns(&self) -> usize {
        (((self.view.0 + TILE_GAP) / (TILE + TILE_GAP)).floor() as usize).max(2)
    }

    /// Side of a cover in the grid and on the shelves, so that a row fills the width.
    pub fn tile_side(&self) -> f32 {
        let columns = self.tile_columns() as f32;
        ((self.view.0 - (columns - 1.0) * TILE_GAP) / columns).floor().max(1.0)
    }

    /// Songs on a shelf that lie beside each other.
    fn shelf_song_columns(&self) -> usize {
        ((self.view.0 / 330.0) as usize).clamp(1, 3)
    }

    /// Top of the opened album, below the row of its cover.
    pub fn panel_top(&self, index: usize) -> f32 {
        self.geometry.y(index) + self.geometry.row + TILE_GAP / 2.0
    }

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
        if self.view.0 < NARROW { 132.0 } else { 244.0 }
    }

    pub fn panel_extra(&self, songs: usize) -> f32 {
        let tracks = PANEL_HEAD + songs.min(MAX_TRACKS) as f32 * TRACK + PANEL_FOOT;
        tracks.max(self.cover_side()) + TILE_GAP / 2.0
    }

    /// Height of the row of what was played last, with the space below it. It comes with the shelves.
    fn recent_height(&self) -> f32 {
        if self.recent.is_empty() || !self.shelved() || self.ids.len() == 0 {
            return 0.0;
        }
        SHELF_HEAD + self.tile_side() + TILE_TEXT + SHELF_FOOT + 16.0
    }

    pub fn layout(&mut self) {
        let head = match self.page {
            Page::Artist(_) | Page::Playlist(_) if self.view.0 < NARROW => PAGE_HEAD_SMALL,
            Page::Artist(_) | Page::Playlist(_) => PAGE_HEAD,
            Page::Online => HOME_HEAD + self.recent_height(),
            _ => 0.0,
        };
        let columns = if self.tiled() { self.tile_columns() } else { 1 };
        let (row, gap) = match self.ids.kind() {
            _ if self.shelved() => (SHELF_HEAD + self.tile_side() + TILE_TEXT + SHELF_FOOT, 16.0),
            ListKind::Albums | ListKind::Playlists => (self.tile_side() + TILE_TEXT, TILE_GAP),
            ListKind::Songs => (56.0, 2.0),
            ListKind::Artists => (60.0, 2.0),
        };
        let open = self.opened.as_ref().map(|opened| (opened.index / columns, self.panel_extra(opened.songs.len())));
        self.geometry = Geometry { head, row, gap, count: self.ids.len(), columns, open };
    }
}

impl App {
    pub fn wire_collection(self: &Rc<Self>, ui: &Ui) {
        let state = self.collection.borrow();
        ui.set_online_name(self.library.online().map_or("", |online| online.name()).into());
        ui.set_tiles(state.tiles.model());
        ui.set_songs(state.songs.model());
        ui.set_artists(state.artists.model());
        ui.set_shelves(state.shelves.model());
        ui.set_recent(state.recent_cards.clone().into());
        let clear = self.on(|app, ()| app.clear_recent());
        ui.on_recent_clear(move || clear(()));
        ui.on_go(self.on(|app, place: i32| {
            app.go(match place {
                1 => Page::Songs,
                2 => Page::Artists,
                3 => Page::Playlists,
                6 => Page::Settings,
                7 => Page::Online,
                10 => app.collection.borrow().library,
                _ => Page::Albums,
            })
        }));
        let back = self.on(|app, ()| app.step_back());
        ui.on_go_back(move || {
            back(());
        });
        let everything = self.on(|app, ()| app.show_everything());
        ui.on_show_everything(move || everything(()));
        ui.on_sort_by(self.on(|app, order: i32| {
            app.sort_by(match order {
                2 => Sort::Artist,
                3 => Sort::Year,
                _ => Sort::Title,
            })
        }));
        let open = self.on(|app, (shelf, card): (i32, i32)| app.card(shelf as usize, card as usize, false));
        ui.on_card_open(move |shelf, card| open((shelf, card)));
        let play = self.on(|app, (shelf, card): (i32, i32)| app.card(shelf as usize, card as usize, true));
        ui.on_card_play(move |shelf, card| play((shelf, card)));
        ui.on_selection_act(self.on(|app, what| app.selection_act(what)));
        let viewport = self.on(|app, view: (f32, f32)| app.list_resized(view));
        ui.on_list_viewport(move |width, height| viewport((width, height)));
        ui.on_list_scrolled(self.on(|app, y: f32| {
            {
                let mut state = app.collection.borrow_mut();
                if (state.scroll + y).abs() > 1.0 {
                    state.returning = None;
                }
                state.scroll = -y;
            }
            app.show_rows(false);
        }));
        ui.on_rail_to(self.on(|app, at: f32| app.rail_to(at)));
        let click =
            self.on(|app, (index, control, shift): (i32, bool, bool)| app.row_click(index as usize, control, shift));
        ui.on_row_click(move |index, control, shift| click((index, control, shift)));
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
            app.add_to_queue(songs.unwrap_or_default());
        });
        ui.on_panel_queue(move || queue(()));
        let play = self.on(|app, ()| app.play_page());
        ui.on_play_page(move || play(()));
        let shuffle = self.on(|app, ()| app.shuffle_page());
        ui.on_shuffle_page(move || shuffle(()));
    }

    // ---- Which list ----------------------------------------------------------------------------

    /// Melofy opens with the front page of the online service, or with the albums without one.
    fn hour(&self) -> u16 {
        // Two pictures of the same scene must be equal.
        if self.options.test.snapshot.is_some() { 20 } else { crate::local_hour() }
    }

    pub fn sort_by(self: &Rc<Self>, sort: Sort) {
        let songs = self.collection.borrow().page == Page::Songs;
        self.change(|s| if songs { s.song_sort = sort } else { s.album_sort = sort });
    }

    /// Asks for the list of the current place. Filtering runs on the worker, because it looks at
    /// every title; whole lists are ready at once, so that a place never appears empty first.
    pub fn load_list(self: &Rc<Self>, keep_place: bool) {
        let mut state = self.collection.borrow_mut();
        state.serial += 1;
        state.renewed = false;
        if !keep_place {
            state.visits.next = None;
        }
        let (serial, page, sort, filter) = (state.serial, state.page, state.sort(), state.filter.clone());
        drop(state);
        if !filter.is_empty() && page.is_whole() {
            return self.work(Job::List { serial, kind: page.kind(), filter, sort });
        }
        // Coming here again is a wish to see it, so a list that failed gets another chance.
        if let Some((list, ListState::Failed(_))) = self.online_list(page) {
            self.library.online().inspect(|online| online.reload(list));
        }
        self.show_list(self.whole_list(page, sort), keep_place);
    }

    pub fn list_arrived(self: &Rc<Self>, serial: u64, ids: Ids) {
        if self.collection.borrow().serial == serial {
            if self.collection.borrow().renewed {
                self.renew_list(ids);
            } else {
                self.show_list(ids, true);
            }
        }
    }

    /// The library has changed. The same list comes again, and the place in it stays.
    pub fn reload_list(self: &Rc<Self>) {
        let mut state = self.collection.borrow_mut();
        let (page, sort, filter) = (state.page, state.sort(), state.filter.clone());
        if !filter.is_empty() && page.is_whole() {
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
        if self.collection.borrow().ids.len() == 0 && ids.len() > 0 {
            self.look_up_recent();
            self.turn_page();
        }
        let (scroll, closed) = {
            let mut state = self.collection.borrow_mut();
            let old = std::mem::replace(&mut state.ids, ids);
            state.cursor = state.cursor.and_then(|at| old.find_in(at, &state.ids));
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

    /// The online list that a place shows, and how far it is.
    pub fn online_list(&self, page: Page) -> Option<(PlaylistId, ListState)> {
        let online = self.library.online()?;
        let list = match page {
            Page::Online => online.home(),
            Page::Playlist(list) if list.is_online() => list,
            _ => return None,
        };
        Some((list, online.state(list)))
    }

    fn whole_list(&self, page: Page, sort: Sort) -> Ids {
        if let (Some(online), Some((list, _))) = (self.library.online(), self.online_list(page)) {
            // One list shows one kind of row. Where the service mixes them, most of it is shown.
            let (songs, lists) = (self.library.playlist_songs(list), online.lists(list));
            return if songs.len() > lists.len() || page != Page::Online && lists.is_empty() {
                Ids::Songs(songs)
            } else {
                Ids::Playlists(lists)
            };
        }
        match page {
            Page::Artist(artist) => Ids::Albums(self.library.artist_albums(artist)),
            Page::Playlist(playlist) => Ids::Songs(self.library.playlist_songs(playlist)),
            Page::Settings | Page::Online => Ids::Albums(Arc::new([])),
            _ => worker::list(&*self.library, page.kind(), "", sort),
        }
    }

    fn show_list(self: &Rc<Self>, ids: Ids, keep_place: bool) {
        self.drop_panels();
        self.look_up_recent();
        let (scroll, visit) = {
            let mut state = self.collection.borrow_mut();
            state.ids = ids;
            let visit = state.visits.next.take().filter(|_| keep_place).unwrap_or_default();
            state.cursor = visit.cursor.filter(|cursor| *cursor < state.ids.len());
            state.track = None;
            state.layout();
            state.scroll = visit.scroll.min(state.geometry.max_scroll(state.view.1));
            state.returning = Some(visit.scroll).filter(|wish| *wish > state.scroll);
            (state.scroll, visit)
        };
        self.describe();
        self.scroll_to(scroll, false);
        self.show_rows(true);
        self.show_cursor();
        self.show_rail();
        self.show_settings();
        // The album that was open is open again, and the list stands where it stood.
        if let Some(album) = visit.opened {
            let index = match &self.collection.borrow().ids {
                Ids::Albums(ids) => ids.iter().position(|id| *id == album),
                _ => None,
            };
            if let Some(index) = index {
                self.open_album(index);
                let last = self.collection.borrow().geometry.max_scroll(self.collection.borrow().view.1);
                self.scroll_to(visit.scroll.min(last), false);
            }
        }
    }

    /// For the driver: the first start without any music.
    pub fn show_empty(self: &Rc<Self>) {
        self.show_list(Ids::Albums(Arc::new([])), false);
    }

    /// Texts around the list.
    pub fn describe(&self) {
        let state = self.collection.borrow();
        let page = state.page;
        let status = self.status();
        let status = status.as_ref();
        let ui = self.ui();
        let (number, state_kind) = (state.ids.len(), state.ids.kind());
        let count = match state.ids {
            Ids::Albums(_) => music::counted(number, "album", "albums", status),
            Ids::Songs(_) => music::counted(number, "song", "songs", status),
            Ids::Artists(_) => music::counted(number, "artist", "artists", status),
            Ids::Playlists(_) => text::count(number, "playlist", "playlists"),
        };
        let online = self.online_list(page).map(|(_, state)| state);
        let count = match online {
            _ if page == Page::Online => String::new(),
            Some(ListState::Loading) if number == 0 => "Loading".into(),
            Some(state) => {
                let (one, many) =
                    if matches!(state_kind, ListKind::Songs) { ("song", "songs") } else { ("list", "lists") };
                let more = if state == ListState::Loading { ", more to come" } else { "" };
                text::count(number, one, many) + more
            }
            None => count,
        };
        let list = if let Page::Playlist(id) = page { self.library.playlist(id) } else { None };
        let title: Arc<str> = match page {
            Page::Artist(id) => self.library.artist(id).map_or_else(Default::default, |artist| artist.name),
            Page::Playlist(_) => list.as_ref().map_or_else(Default::default, |list| list.title.clone()),
            Page::Online => text::greeting(self.hour()).into(),
            _ => Default::default(),
        };
        let count = match &state.ids {
            Ids::Songs(songs) if matches!(page, Page::Playlist(_)) => count + &self.together(songs),
            _ => count,
        };
        let art = match page {
            Page::Artist(id) => self.artist_art(id),
            _ => list.as_ref().and_then(Art::of_list),
        };
        let small = state.geometry.head < PAGE_HEAD;
        self.page_cover(art, if small { 112.0 } else { 176.0 });
        ui.set_page_fill(match &art {
            Some(Art::One(album) | Art::Four([album, ..])) => self.fill_of(*album),
            None => list.as_ref().map_or(slint::Color::default(), |list| plate(list.bands.first())),
        });
        ui.set_page_kind(match page {
            Page::Artist(_) => "Artist".into(),
            Page::Playlist(id) if id.is_online() => self.library.online().map_or("", |online| online.name()).into(),
            _ => "Playlist".into(),
        });
        ui.set_place(page.number());
        ui.set_back_text(self.back_text().into());
        ui.set_page_note(if title.is_empty() { "".into() } else { count.as_str().into() });
        // The head of a page says it already.
        ui.set_count_text(if title.is_empty() { count.into() } else { "".into() });
        ui.set_page_title(title.as_ref().into());
        ui.set_sort_text(if matches!(page, Page::Albums | Page::Songs) {
            text::sort(state.sort()).into()
        } else {
            "".into()
        });
        ui.set_filter_text(if state.filter.is_empty() {
            "".into()
        } else {
            slint::format!("with “{}”", state.filter)
        });
        ui.set_song_order(match state.song_sort {
            Sort::Title => 1,
            Sort::Artist => 2,
            Sort::Year => 3,
            Sort::RecentlyAdded => 0,
        });
        ui.set_can_columns(page == Page::Songs);
        ui.set_scan(match status.and_then(|status| status.scan) {
            None => 2.0,
            Some(scan) if scan.total == 0 => -1.0,
            Some(scan) => (scan.done as f32 / scan.total as f32).min(1.0),
        });
        let no_folder = status.is_none_or(|status| status.folders.is_empty());
        ui.set_first_start(number == 0 && no_folder && matches!(page, Page::Albums | Page::Songs | Page::Artists));
        ui.set_head_height(state.geometry.head);
        ui.set_recent_height(state.recent_height());
        ui.set_list_height(state.geometry.total());
        ui.set_row_count(number as i32);
        let (empty, hint, action): (String, String, &str) = match (number, page, state.filter.as_str()) {
            (1.., _, _) | (_, Page::Settings, _) => Default::default(),
            (_, _, filter) if !filter.is_empty() => {
                (format!("Nothing called {filter}"), "Try fewer letters, or look in another place.".into(), "")
            }
            (_, Page::Online | Page::Playlist(_), _) if online.is_some() => {
                let name = self.library.online().map_or("", |online| online.name());
                match online {
                    Some(ListState::Failed(problem)) => {
                        ("Nothing came".into(), text::list_problem(problem, name), "Try again")
                    }
                    Some(ListState::Ready) => {
                        ("Nothing here".into(), format!("{name} has nothing to show for this."), "")
                    }
                    _ => ("One moment".into(), format!("Asking {name}."), ""),
                }
            }
            (_, Page::Playlists, _) if self.library.online().is_some() => {
                ("No playlists yet".into(), "Sign in with Google to see your own here.".into(), "Sign in")
            }
            (_, Page::Playlists, _) => ("No playlists yet".into(), "".into(), ""),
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
        self.side_follows_width();
        let mut state = self.collection.borrow_mut();
        if state.view == view {
            return;
        }
        state.view = view;
        state.layout();
        let total = state.geometry.total();
        // Pages differ a little in height, so the end of a list may be reached only now.
        let back = state.returning.take().map(|wish| wish.min(state.geometry.max_scroll(view.1)));
        drop(state);
        self.describe();
        self.ui().set_list_height(total);
        if let Some(scroll) = back {
            self.scroll_to(scroll, false);
        }
        self.refresh_panel();
        self.show_columns();
        self.show_rows(true);
        self.show_rail();
        self.show_settings();
    }

    pub fn show_rows(&self, fresh: bool) {
        let state = self.collection.borrow();
        let g = state.geometry;
        if state.view.0 <= 0.0 {
            return;
        }
        let range = g.visible(state.scroll, state.view.1);
        let playing = (self.playing_song(), self.playing_album());
        let kind = state.ids.kind();
        let (tiled, shelved) = (state.tiled(), state.shelved());
        let on_artist = matches!(state.page, Page::Artist(_));
        let years = self.settings.borrow().song_columns.year;
        if !tiled {
            state.tiles.clear();
        }
        if kind != ListKind::Songs {
            state.songs.clear();
        }
        if kind != ListKind::Artists {
            state.artists.clear();
        }
        if !shelved {
            state.shelves.clear();
            state.cards.borrow_mut().clear();
        }
        let side = state.tile_side();
        self.set_art_sides(side);
        let ui = self.ui();
        ui.set_tile_side(side);
        ui.set_shelf_columns(state.tile_columns() as i32);
        let mut pictures = self.art.borrow_mut();
        let (mut missing, mut picks) = (Vec::new(), Vec::new());
        let place = |index: usize| ((index % g.columns) as f32 * (side + TILE_GAP), g.base_y(index));
        let mut size = Size::Thumb;
        match &state.ids {
            Ids::Albums(ids) => {
                size = Size::Tile;
                state.tiles.show(range, fresh, |index| {
                    let album = self.library.album(ids[index])?;
                    let (x, y) = place(index);
                    Some(Tile {
                        index: index as i32,
                        row: g.row_of(index) as i32,
                        x,
                        y,
                        title: album.title.as_ref().into(),
                        by: match (on_artist, album.year) {
                            (true, 0) => text::count(album.songs as usize, "song", "songs").into(),
                            (true, year) => text::number(year),
                            _ => album.artist.as_ref().into(),
                        },
                        fill: colour(album.spine),
                        cover: pictures.find(Size::Tile, Some(Art::One(album.id)), &mut missing),
                        playing: playing.1 == Some(album.id),
                        selected: state.selection.has(album.id.0),
                    })
                });
            }
            Ids::Playlists(ids) if shelved => {
                size = Size::Tile;
                ui.set_shelf_height(g.row);
                ui.set_shelf_song_columns(state.shelf_song_columns() as i32);
                if fresh {
                    // The first one is as wide as two.
                    let count = state.tile_columns() - 1;
                    let songs = state.recent.iter().take(count).filter_map(|id| self.library.song(*id));
                    let cards = songs.map(|song| self.song_card(&song, Size::Tile, &mut pictures, &mut missing));
                    renew(&state.recent_cards, cards.collect());
                }
                let mut kept = state.cards.borrow_mut();
                kept.retain(|list, _| ids[range.clone()].contains(list));
                state.shelves.show(range, fresh, |index| {
                    let list = self.library.playlist(ids[index])?;
                    let (songs, cards) = self.cards(&state, list.id, &mut pictures, (&mut picks, &mut missing));
                    let model = kept.entry(list.id).or_default();
                    renew(model, cards);
                    Some(Shelf {
                        index: index as i32,
                        y: g.base_y(index),
                        title: list.title.as_ref().into(),
                        songs,
                        cards: model.clone().into(),
                    })
                });
            }
            Ids::Playlists(ids) => {
                size = Size::Tile;
                state.tiles.show(range, fresh, |index| {
                    let list = self.library.playlist(ids[index])?;
                    let (x, y) = place(index);
                    Some(Tile {
                        index: index as i32,
                        row: g.row_of(index) as i32,
                        x,
                        y,
                        title: list.title.as_ref().into(),
                        by: list_note(&list).into(),
                        fill: plate(list.bands.first()),
                        cover: pictures.find(Size::Tile, Art::of_list(&list), &mut missing),
                        ..Tile::default()
                    })
                });
            }
            Ids::Songs(ids) => state.songs.show(range, fresh, |index| {
                let song = self.library.song(ids[index])?;
                let album = self.library.album(song.album);
                Some(SongLine {
                    index: index as i32,
                    y: g.base_y(index),
                    // In a playlist, the place in it says more than the place on some album.
                    number: match state.page {
                        Page::Songs => text::number(song.track),
                        _ => slint::format!("{}", index + 1),
                    },
                    title: song.title.as_ref().into(),
                    artist: song.artist.as_ref().into(),
                    album: song.album_title.as_ref().into(),
                    year: match &album {
                        Some(album) if years => text::number(album.year),
                        _ => "".into(),
                    },
                    time: text::length(song.length),
                    fill: album.map_or(plain(), |album| colour(album.spine)),
                    cover: pictures.find(Size::Thumb, Some(Art::One(song.album)), &mut missing),
                    playing: playing.0 == Some(song.id),
                    silent: !song.playable,
                    selected: state.selection.has(song.id.0),
                })
            }),
            Ids::Artists(ids) => state.artists.show(range, fresh, |index| {
                let artist = self.library.artist(ids[index])?;
                let art = self.artist_art(artist.id);
                Some(ArtistLine {
                    index: index as i32,
                    y: g.base_y(index),
                    name: artist.name.as_ref().into(),
                    note: text::count(artist.albums as usize, "album", "albums").into(),
                    fill: if let Some(Art::One(album)) = art { self.fill_of(album) } else { plain() },
                    cover: pictures.find(Size::Thumb, art, &mut missing),
                })
            }),
        }
        // Rows that stayed were not looked at, and their pictures may still be on the way.
        if fresh || !missing.is_empty() {
            pictures.ask(Asker::List, size, missing);
        }
        if fresh || !picks.is_empty() {
            pictures.ask(Asker::Picks, Size::Thumb, picks);
        }
    }

    /// What lies on a shelf: whether these are songs, and as many as there is room for.
    fn shelf(&self, state: &CollectionState, list: PlaylistId) -> Ids {
        let songs = self.library.playlist_songs(list);
        let lists = self.library.online().map_or_else(Default::default, |online| online.lists(list));
        if songs.len() > lists.len() {
            let most = SHELF_SONGS * state.shelf_song_columns();
            Ids::Songs(songs.iter().copied().take(most).collect())
        } else {
            Ids::Playlists(lists.iter().copied().take(state.tile_columns()).collect())
        }
    }

    fn cards(
        &self,
        state: &CollectionState,
        list: PlaylistId,
        pictures: &mut crate::art::ArtState,
        (picks, missing): (&mut Vec<Art>, &mut Vec<Art>),
    ) -> (bool, Vec<Card>) {
        match self.shelf(state, list) {
            Ids::Songs(songs) => {
                let songs = songs.iter().filter_map(|id| self.library.song(*id));
                (true, songs.map(|song| self.song_card(&song, Size::Thumb, pictures, picks)).collect())
            }
            Ids::Playlists(lists) => {
                let card = |list: Playlist| Card {
                    title: list.title.as_ref().into(),
                    by: list_note(&list).into(),
                    fill: plate(list.bands.first()),
                    cover: pictures.find(Size::Tile, Art::of_list(&list), missing),
                    ..Card::default()
                };
                (false, lists.iter().filter_map(|id| self.library.playlist(*id)).map(card).collect())
            }
            _ => (false, Vec::new()),
        }
    }

    fn song_card(
        &self,
        song: &melofy_api::Song,
        size: Size,
        pictures: &mut crate::art::ArtState,
        missing: &mut Vec<Art>,
    ) -> Card {
        Card {
            title: song.title.as_ref().into(),
            by: song.artist.as_ref().into(),
            time: text::length(song.length),
            fill: self.fill_of(song.album),
            cover: pictures.find(size, Some(Art::One(song.album)), missing),
            playing: self.playing_song() == Some(song.id),
        }
    }

    /// The song or the list at a place on a shelf.
    pub fn card_at(&self, shelf: usize, card: usize) -> (Option<SongId>, Option<PlaylistId>) {
        let state = self.collection.borrow();
        if shelf == RECENT {
            return (state.recent.get(card).copied(), None);
        }
        let Ids::Playlists(shelves) = &state.ids else { return (None, None) };
        let Some(list) = shelves.get(shelf).copied() else { return (None, None) };
        match self.shelf(&state, list) {
            Ids::Songs(songs) => (songs.get(card).copied(), None),
            Ids::Playlists(lists) => (None, lists.get(card).copied()),
            _ => (None, None),
        }
    }

    /// A click on something on a shelf: a song plays with music like it, a list opens.
    fn card(self: &Rc<Self>, shelf: usize, card: usize, play: bool) {
        match self.card_at(shelf, card) {
            // The last song may still be in the player, at the place where it was left.
            (Some(song), _) if shelf == RECENT && self.playing_song() == Some(song) => self.send(Command::TogglePlay),
            (Some(song), _) if !song.is_online() => {
                if let Some(details) = self.library.song(song) {
                    self.send(Command::PlayAlbum { album: details.album, from: Some(song) });
                }
            }
            (Some(song), _) => self.send(Command::PlayRadio(song)),
            (_, Some(playlist)) if play => self.send(Command::PlayPlaylist { playlist, from: None }),
            (_, Some(playlist)) => self.go(Page::Playlist(playlist)),
            _ => {}
        }
    }

    // ---- What was played last ------------------------------------------------------------------

    /// The song has begun to sound. Of each album, only the newest song stays.
    pub fn remember_song(&self, song: &melofy_api::Song) {
        let Some(name) = self.library.lasting_name(song.id) else { return };
        if self.settings.borrow().recent.first() == Some(&name) {
            return;
        }
        let mut recent = self.settings.borrow().recent.clone();
        recent.retain(|old| {
            *old != name
                && self
                    .library
                    .song_named(old)
                    .and_then(|old| self.library.song(old))
                    .is_some_and(|old| old.album != song.album)
        });
        recent.insert(0, name);
        self.keep_recent(recent);
    }

    /// No other part uses these, so nobody else is told. This happens with every song.
    pub fn keep_recent(&self, recent: Vec<String>) -> Vec<String> {
        let mut settings = self.settings.borrow_mut();
        let old = std::mem::replace(&mut settings.recent, recent);
        self.preferences.set(settings.clone());
        old
    }

    fn clear_recent(self: &Rc<Self>) {
        let old = self.keep_recent(Vec::new());
        self.recent_changed();
        self.say_undo("What you played last is cleared.", crate::app::Undo::Recent(old));
    }

    pub fn recent_changed(self: &Rc<Self>) {
        self.look_up_recent();
        self.reload_list();
    }

    fn look_up_recent(&self) {
        let mut state = self.collection.borrow_mut();
        state.recent = if state.page == Page::Online {
            self.settings.borrow().recent.iter().filter_map(|name| self.library.song_named(name)).collect()
        } else {
            Vec::new()
        };
    }

    /// The page fades in.
    pub fn turn_page(&self) {
        let ui = self.ui();
        ui.set_page_serial(ui.get_page_serial() + 1);
    }

    pub fn artist_art(&self, artist: ArtistId) -> Option<Art> {
        self.library.artist_albums(artist).first().copied().map(Art::One)
    }

    /// The colour of an album, for the time until its cover is there.
    pub fn fill_of(&self, album: AlbumId) -> slint::Color {
        self.library.album(album).map_or(plain(), |album| colour(album.spine))
    }

    /// ", 1 h 31 min", if the length of every song is known.
    fn together(&self, songs: &[SongId]) -> String {
        let mut all = Duration::ZERO;
        if songs.is_empty() || songs.len() > 1000 {
            return String::new();
        }
        for song in songs {
            match self.library.song(*song) {
                Some(song) if !song.length.is_zero() => all += song.length,
                _ => return String::new(),
            }
        }
        format!(", {}", text::duration(all))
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

    pub fn row_click(self: &Rc<Self>, index: usize, control: bool, shift: bool) {
        let kind = self.collection.borrow().ids.kind();
        self.set_cursor(Some(index), None, false);
        if (control || shift) && self.choose(index, shift) {
            return;
        }
        self.choose_one(index);
        match kind {
            ListKind::Albums => self.toggle_album(index),
            ListKind::Songs => {}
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
            if let Some(details) = self.library.song(song) {
                let y = self.window.get_list_y() + state.geometry.y(index) - state.scroll + 6.0;
                self.fly_from(details.album, [self.window.get_list_x() + crate::columns::TITLE, y, THUMB]);
            }
            drop(state);
            return match page {
                Page::Playlist(playlist) if self.library.online().is_some_and(|online| online.is_search(playlist)) => {
                    self.send(Command::PlayRadio(song))
                }
                Page::Playlist(playlist) => self.send(Command::PlayPlaylist { playlist, from: Some(index) }),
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
                    self.send(Command::PlayPlaylist { playlist, from: None });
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
        let (x, side, top) = if open {
            (16.0, state.cover_side() - 32.0, state.panel_top(index) + 16.0)
        } else {
            let side = state.tile_side();
            ((index % state.geometry.columns) as f32 * (side + TILE_GAP), side, state.geometry.y(index))
        };
        let y = self.window.get_list_y() + top - state.scroll;
        drop(state);
        self.fly_from(album, [self.window.get_list_x() + x, y, side]);
        self.send(Command::PlayAlbum { album, from });
    }

    fn play_page(self: &Rc<Self>) {
        let page = self.collection.borrow().page;
        match page {
            Page::Playlist(playlist) if self.collection.borrow().ids.kind() == ListKind::Songs => {
                self.send(Command::PlayPlaylist { playlist, from: None })
            }
            _ => self.row_play(0),
        }
    }

    /// The songs of the page in any order, beginning anywhere.
    fn shuffle_page(self: &Rc<Self>) {
        let (page, songs) = {
            let state = self.collection.borrow();
            let songs: Vec<SongId> = match &state.ids {
                Ids::Songs(ids) => ids.to_vec(),
                Ids::Albums(ids) => ids.iter().flat_map(|id| self.library.album_songs(*id).to_vec()).collect(),
                _ => Vec::new(),
            };
            (state.page, songs)
        };
        if songs.is_empty() {
            return self.play_page();
        }
        // The clock is random enough for a first song.
        let any = std::time::UNIX_EPOCH.elapsed().map_or(0, |time| time.subsec_micros() as usize) % songs.len();
        self.send(Command::SetShuffle(true));
        match page {
            Page::Playlist(playlist) => self.send(Command::PlayPlaylist { playlist, from: Some(any) }),
            _ => {
                let mut songs = songs;
                songs.rotate_left(any);
                self.send(Command::PlaySongs(songs.into()));
            }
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
                        Some(track) => (state.panel_top(index) + PANEL_HEAD + track as f32 * TRACK, TRACK),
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
    }

    /// Number of songs of the opened album, if the cursor is on it.
    pub fn tracks_at_cursor(&self) -> Option<usize> {
        let state = self.collection.borrow();
        let opened = state.opened.as_ref()?;
        (Some(opened.index) == state.cursor).then(|| opened.songs.len().min(MAX_TRACKS))
    }

    pub fn page_rows(&self) -> usize {
        let state = self.collection.borrow();
        ((state.view.1 / state.geometry.pitch().max(1.0)) as usize).saturating_sub(1).max(1) * state.geometry.columns
    }
}

/// Changes only what is different, so that the cards keep the focus.
fn renew(model: &VecModel<Card>, cards: Vec<Card>) {
    if model.row_count() != cards.len() {
        return model.set_vec(cards);
    }
    for (at, card) in cards.into_iter().enumerate() {
        if model.row_data(at).as_ref() != Some(&card) {
            model.set_row_data(at, card);
        }
    }
}

/// Beside the name of a list.
pub fn list_note(list: &melofy_api::Playlist) -> String {
    if list.note.is_empty() { text::count(list.songs as usize, "song", "songs") } else { list.note.trim().into() }
}

pub fn colour(rgb: melofy_api::Rgb) -> slint::Color {
    slint::Color::from_rgb_u8(rgb.0, rgb.1, rgb.2)
}

/// The first colour of a playlist.
pub fn plate(rgb: Option<&melofy_api::Rgb>) -> slint::Color {
    rgb.map_or(plain(), |rgb| colour(*rgb))
}

/// Where nothing is known about a colour.
fn plain() -> slint::Color {
    slint::Color::from_rgb_u8(0x6B, 0x68, 0x78)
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
row_data!(Tile, SongLine, ArtistLine, Shelf, crate::QueueLine);
