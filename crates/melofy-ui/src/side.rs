//! The main menu with its names, and the panel beside the list: lyrics, or what plays next.

use std::rc::Rc;

use melofy_api::{AlbumId, Command, EntryId, LibraryCommand, Origin, Side, SongId, Sort};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

use crate::app::{App, Undo};
use crate::art::{Art, Asker, Size};
use crate::rows::Rows;
use crate::{Fresh, QueueLine, Ui, text};

/// From this width of the window on, the panel stands beside the list; below, it lies over it.
/// The same number is in ui/app.slint.
const DOCKED: f32 = 1080.0;
const HEADER: f32 = 40.0;
const ROW: f32 = 56.0;
/// Newest albums in the open menu.
const FRESH: usize = 8;

enum Line {
    Header(String),
    Song(EntryId, SongId, bool),
}

pub struct SideState {
    docked: bool,
    /// Every line and where it begins. Only those that can be seen are looked up in the library.
    lines: Vec<(f32, Line)>,
    rows: Rows<QueueLine>,
    /// What can be seen: where it begins, and how much.
    view: (f32, f32),
    fresh: Vec<AlbumId>,
    fresh_lines: Rc<VecModel<Fresh>>,
}

impl Default for SideState {
    fn default() -> Self {
        Self {
            docked: false,
            lines: Vec::new(),
            rows: Rows::new(),
            view: (0.0, 0.0),
            fresh: Vec::new(),
            fresh_lines: Rc::default(),
        }
    }
}

impl App {
    pub fn wire_side(self: &Rc<Self>, ui: &Ui) {
        ui.set_queue(self.side.borrow().rows.model());
        ui.set_fresh(ModelRc::from(self.side.borrow().fresh_lines.clone()));
        let lyrics = self.on(|app, ()| app.toggle_side(Side::Lyrics));
        ui.on_toggle_lyrics(move || lyrics(()));
        let queue = self.on(|app, ()| app.toggle_side(Side::Queue));
        ui.on_toggle_queue(move || queue(()));
        let scrolled = self.on(|app, view: (f32, f32)| {
            app.side.borrow_mut().view = view;
            app.show_queue_rows(false);
        });
        ui.on_queue_scrolled(move |y, height| scrolled((y, height)));
        ui.on_queue_jump(self.on(|app, id: SharedString| app.entry(&id, Command::JumpTo)));
        ui.on_queue_remove(self.on(|app, id: SharedString| app.remove_entry(&id)));
        let clear = self.on(|app, ()| app.clear_queue());
        ui.on_queue_clear(move || clear(()));
        let drawer = self.on(|app, ()| app.toggle_drawer());
        ui.on_toggle_drawer(move || drawer(()));
        let act = self.on(|app, (what, number): (i32, i32)| app.drawer_act(what, number as usize));
        ui.on_drawer_act(move |what, number| act((what, number)));
    }

    // ---- Which panel ---------------------------------------------------------------------------

    pub fn side(&self) -> Side {
        let ui = self.ui();
        match (ui.get_lyrics_open(), ui.get_queue_open()) {
            (true, _) => Side::Lyrics,
            (_, true) => Side::Queue,
            _ => Side::None,
        }
    }

    pub fn show_side(self: &Rc<Self>, side: Side) {
        if self.side() == side {
            return;
        }
        let ui = self.ui();
        ui.set_lyrics_open(side == Side::Lyrics);
        ui.set_queue_open(side == Side::Queue);
        self.show_queue(true);
        self.retry_lyrics();
        self.lyrics_tick();
        self.keep_time();
    }

    /// The panel beside the list is a setting. One over the list is only for a moment.
    pub fn toggle_side(self: &Rc<Self>, side: Side) {
        let side = if self.side() == side { Side::None } else { side };
        self.set_full(false);
        self.show_side(side);
        if self.side_docked() {
            self.change(|s| s.side = side);
        }
    }

    pub fn side_docked(&self) -> bool {
        self.side.borrow().docked
    }

    /// The window has another width. A panel must not suddenly cover the list.
    pub fn side_follows_width(self: &Rc<Self>) {
        let window = self.window.window();
        let docked = window.size().to_logical(window.scale_factor()).width >= DOCKED;
        if std::mem::replace(&mut self.side.borrow_mut().docked, docked) != docked {
            self.show_side(self.usual_side());
        }
    }

    /// What stands beside the list by itself: nothing without a song, because it would be empty.
    pub fn usual_side(&self) -> Side {
        let song = self.snapshot.borrow().song.is_some();
        if song && self.side_docked() { self.settings.borrow().side } else { Side::None }
    }

    // ---- Queue ---------------------------------------------------------------------------------

    fn entry(&self, id: &str, command: fn(EntryId) -> Command) {
        // A 64-bit number does not fit into a number of the window, so it travels as text.
        if let Ok(id) = id.parse() {
            self.send(command(EntryId(id)));
        }
    }

    fn remove_entry(self: &Rc<Self>, id: &str) {
        let queue = self.queue.borrow().clone();
        let Some(entry) = queue.upcoming.iter().find(|entry| entry.id.0.to_string() == id) else { return };
        self.send(Command::RemoveFromQueue(entry.id));
        let title = self.library.song(entry.song).map_or("The song".into(), |song| song.title);
        self.say_undo(format!("{} left the queue.", text::shortened(&title, 40)), Undo::Queue);
    }

    pub fn show_queue(&self, first: bool) {
        let new = self.player.queue();
        let old = self.queue.replace(new.clone());
        let ui = self.ui();
        if !ui.get_queue_open() || (!first && old.version == new.version) {
            return;
        }
        let (mut lines, mut y) = (Vec::with_capacity(new.upcoming.len() + 4), 0.0);
        let mut push = |line: Line| {
            let height = if matches!(line, Line::Header(_)) { HEADER } else { ROW };
            lines.push((y, line));
            y += height;
        };
        if let Some(current) = new.current {
            push(Line::Header("Playing now".into()));
            push(Line::Song(current.id, current.song, true));
        }
        let mut group = None;
        for entry in new.upcoming.iter() {
            if group.replace(entry.origin) != Some(entry.origin) {
                push(Line::Header(match entry.origin {
                    Origin::User => "Next".into(),
                    Origin::Album(id) => {
                        format!("Next from {}", self.library.album(id).map_or("the album".into(), |a| a.title))
                    }
                    Origin::Playlist(id) => {
                        format!("Next from {}", self.library.playlist(id).map_or("the playlist".into(), |p| p.title))
                    }
                }));
            }
            push(Line::Song(entry.id, entry.song, false));
        }
        self.side.borrow_mut().lines = lines;
        let count = text::count(new.upcoming.len(), "song", "songs");
        ui.set_queue_note(if new.upcoming.is_empty() { "".into() } else { count.into() });
        ui.set_queue_height(y + 16.0);
        self.show_queue_rows(true);
    }

    pub fn show_queue_rows(&self, fresh: bool) {
        if !self.ui().get_queue_open() {
            return;
        }
        let state = self.side.borrow();
        let (top, height) = state.view;
        let first = state.lines.partition_point(|(y, _)| *y <= top - ROW).saturating_sub(1);
        let last = state.lines.partition_point(|(y, _)| *y < top + height + ROW);
        let mut pictures = self.art.borrow_mut();
        let mut missing = Vec::new();
        state.rows.show(first..last.max(first), fresh, |index| {
            let (y, line) = state.lines.get(index)?;
            let blank = QueueLine { index: index as i32, y: *y, ..QueueLine::default() };
            Some(match line {
                Line::Header(title) => QueueLine { header: true, title: title.into(), ..blank },
                Line::Song(id, song, playing) => {
                    let song = self.library.song(*song)?;
                    QueueLine {
                        id: slint::format!("{}", id.0),
                        title: song.title.as_ref().into(),
                        note: song.artist.as_ref().into(),
                        time: text::length(song.length),
                        playing: *playing,
                        fill: self.fill_of(song.album),
                        cover: pictures.find(Size::Thumb, Some(Art::One(song.album)), &mut missing),
                        ..blank
                    }
                }
            })
        });
        if fresh || !missing.is_empty() {
            pictures.ask(Asker::Queue, Size::Thumb, missing);
        }
    }

    // ---- The menu with its names ---------------------------------------------------------------

    fn toggle_drawer(self: &Rc<Self>) {
        if self.close_drawer() {
            return self.window.invoke_focus_window();
        }
        let ui = self.ui();
        ui.set_list_focused(false);
        ui.set_has_folders(self.status().is_some_and(|status| !status.folders.is_empty()));
        self.side.borrow_mut().fresh =
            self.library.albums("", Sort::RecentlyAdded).iter().copied().take(FRESH).collect();
        self.fill_fresh();
        ui.set_drawer(true);
    }

    /// False if it was not open.
    pub fn close_drawer(&self) -> bool {
        let ui = self.ui();
        if !ui.get_drawer() {
            return false;
        }
        ui.set_drawer(false);
        let mut state = self.side.borrow_mut();
        state.fresh.clear();
        state.fresh_lines.set_vec(Vec::new());
        true
    }

    /// The newest albums in the menu, and their covers as far as they are there.
    pub fn fill_fresh(&self) {
        let state = self.side.borrow();
        if state.fresh.is_empty() {
            return;
        }
        // The rail shows them as rows, the floating menu as tiles.
        let ui = self.ui();
        let size = if ui.get_menu_floating() { Size::Fresh } else { Size::Thumb };
        let side = if ui.get_has_folders() { 104.0 } else { 90.0 };
        let mut pictures = self.art.borrow_mut();
        pictures.set_fresh_side((side * self.window.window().scale_factor()).round() as u32);
        let mut missing = Vec::new();
        let lines: Vec<Fresh> = state
            .fresh
            .iter()
            .filter_map(|id| self.library.album(*id))
            .map(|album| Fresh {
                title: album.title.as_ref().into(),
                by: album.artist.as_ref().into(),
                fill: self.fill_of(album.id),
                cover: pictures.find(size, Some(Art::One(album.id)), &mut missing),
            })
            .collect();
        pictures.ask(Asker::Menu, size, missing);
        if state.fresh_lines.row_count() == lines.len() {
            for (at, line) in lines.into_iter().enumerate() {
                if state.fresh_lines.row_data(at).as_ref() != Some(&line) {
                    state.fresh_lines.set_row_data(at, line);
                }
            }
        } else {
            state.fresh_lines.set_vec(lines);
        }
    }

    fn drawer_act(self: &Rc<Self>, what: i32, number: usize) {
        let album = self.side.borrow().fresh.get(number).copied();
        self.close_drawer();
        match what {
            0 => self.choose_folder(),
            1 => self.library.manage(LibraryCommand::Rescan),
            2 => self.set_compact(true),
            _ => {
                if let Some(album) = album {
                    self.show_album(album);
                }
            }
        }
    }
}
