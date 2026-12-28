//! What lies over the window: queue, menus and the compact window.

use std::rc::Rc;
use std::sync::Arc;

use melofy_api::{AlbumId, Appearance, Command, EntryId, LibraryCommand, Motion, Origin, SongId, Sort};
use slint::{ComponentHandle, SharedString, VecModel};

use crate::app::{App, Undo};
use crate::collection::Page;
use crate::search::SORTS;
use crate::worker::Ids;
use crate::{CompactWindow, MenuLine, QueueLine, Tokens, Ui, text};

/// Prototype: the panel shows the next entries only and says how many follow.
const QUEUE_LINES: usize = 200;
const QUEUE_HEADER: f32 = 40.0;
const QUEUE_ROW: f32 = 44.0;

/// What a menu or the search can do.
#[derive(Clone, Debug)]
pub enum Action {
    PlayRow(usize),
    PlayTrack(usize),
    PlayNext(SongId),
    AddSong(SongId),
    AddAlbum(AlbumId),
    AlbumNext(AlbumId),
    ArtistOf(AlbumId),
    /// An online song, and what goes with it.
    Radio(SongId),
    Full,
    Compact,
    Reduced,
    ChooseFolder,
    Rescan,
    Go(Page),
    Send(Command),
    Shuffle,
    Queue,
    /// Spines or covers.
    View,
    Look(Appearance),
    /// The settings, at this group.
    Setting(&'static str),
    Sort(Sort),
    Column(usize),
    /// Play, play next, add or clear: numbers of `selection_act`.
    Chosen(i32),
}

#[derive(Default)]
pub struct MenuState {
    actions: Vec<Action>,
    /// The list had the focus when the menu opened, and gets it back.
    from_list: bool,
}

impl App {
    pub fn wire_menus(self: &Rc<Self>, ui: &Ui) {
        let toggle = self.on(|app, ()| app.toggle_queue());
        ui.on_toggle_queue(move || toggle(()));
        ui.on_queue_jump(self.on(|app, id: SharedString| app.entry(&id, Command::JumpTo)));
        ui.on_queue_remove(self.on(|app, id: SharedString| app.remove_entry(&id)));
        let clear = self.on(|app, ()| app.clear_queue());
        ui.on_queue_clear(move || clear(()));

        let undo = self.on(|app, ()| app.take_back());
        ui.on_notice_act(move || undo(()));
        let main = self.on(|app, (x, y): (f32, f32)| {
            let mut entries = vec![
                (line("Full Stage", "F11"), Action::Full),
                (line("Compact window", "Ctrl+Shift+M"), Action::Compact),
            ];
            // A generated library has no folders.
            if let Some(status) = app.status() {
                entries.push((after_gap("Add a music folder", ""), Action::ChooseFolder));
                if !status.folders.is_empty() {
                    entries.push((line("Look for new songs", ""), Action::Rescan));
                }
            }
            entries.push((after_gap("Settings", "Ctrl+,"), Action::Go(Page::Settings)));
            app.open_menu(x, y, entries);
        });
        let sort = self.on(|app, (x, y): (f32, f32)| {
            let now = app.collection.borrow().sort();
            let entries =
                SORTS.map(|sort| (MenuLine { checked: sort == now, ..line(text::sort(sort), "") }, Action::Sort(sort)));
            app.open_menu(x, y, entries.into());
        });
        ui.on_sort_menu(move |x, y| sort((x, y)));
        let columns = self.on(|app, (x, y): (f32, f32)| {
            let c = app.settings.borrow().song_columns;
            let all =
                [("Number", c.number), ("Artist", c.artist), ("Album", c.album), ("Year", c.year), ("Time", c.time)];
            let entry = |(at, (name, on)): (usize, (&str, bool))| {
                (MenuLine { checked: on, ..line(name, "") }, Action::Column(at))
            };
            app.open_menu(x, y, all.into_iter().enumerate().map(entry).collect());
        });
        ui.on_columns_menu(move |x, y| columns((x, y)));
        ui.on_main_menu(move |x, y| main((x, y)));
        let row = self.on(|app, (index, x, y): (i32, f32, f32)| app.row_menu(index as usize, x, y));
        ui.on_row_menu(move |index, x, y| row((index, x, y)));
        let track = self.on(|app, (track, x, y): (i32, f32, f32)| {
            let found = app.collection.borrow().track_at(track as usize);
            if let Some((album, song)) = found {
                app.song_menu(Action::PlayTrack(track as usize), song, album, x, y);
            }
        });
        ui.on_track_menu(move |index, x, y| track((index, x, y)));
        ui.on_menu_pick(self.on(|app, index: i32| {
            let action = app.menus.borrow().actions.get(index as usize).cloned();
            app.close_menu();
            if let Some(action) = action {
                app.act(action);
            }
        }));
        let close = self.on(|app, ()| app.close_menu());
        ui.on_menu_close(move || close(()));
        ui.on_compact(self.on(|app, on: bool| app.set_compact(on)));
        let drop = self.on(|app, (index, track): (i32, i32)| app.dropped(index as usize, track));
        ui.on_drag_drop(move |index, track| drop((index, track)));
    }

    // ---- Menus ---------------------------------------------------------------------------------

    fn open_menu(&self, x: f32, y: f32, entries: Vec<(MenuLine, Action)>) {
        let ui = self.ui();
        let (lines, actions): (Vec<_>, Vec<_>) = entries.into_iter().unzip();
        *self.menus.borrow_mut() = MenuState { actions, from_list: ui.get_list_focused() };
        ui.set_list_focused(false);
        ui.set_menu(slint::ModelRc::new(VecModel::from(lines)));
        ui.set_menu_cursor(if ui.get_keyboard() { 0 } else { -1 });
        ui.set_menu_x(x);
        ui.set_menu_y(y);
        ui.set_menu_open(true);
    }

    pub fn close_menu(&self) {
        let ui = self.ui();
        ui.set_menu_open(false);
        if self.menus.borrow().from_list {
            self.window.invoke_focus_list();
        } else {
            self.window.invoke_focus_window();
        }
    }

    pub fn row_menu(self: &Rc<Self>, index: usize, x: f32, y: f32) {
        self.set_cursor(Some(index), None, false);
        let state = self.collection.borrow();
        let (album, song) = (state.album_at(index), state.song_at(index));
        let id = album.map(|id| id.0).or(song.map(|id| id.0));
        let chosen = id.is_some_and(|id| state.selection.has(id));
        drop(state);
        // On one of several chosen rows, the menu is about all of them.
        if chosen && self.chosen() > 0 {
            let play = format!("Play {}", self.ui().get_chosen_text().replace(" chosen", ""));
            return self.open_menu(
                x,
                y,
                vec![
                    (line(&play, ""), Action::Chosen(0)),
                    (line("Play next", ""), Action::Chosen(1)),
                    (line("Add to queue", ""), Action::Chosen(2)),
                    (after_gap("Clear selection", "Esc"), Action::Chosen(3)),
                ],
            );
        }
        self.choose_one(index);
        let state = self.collection.borrow();
        let on_artist = matches!(state.page, Page::Artist(_));
        drop(state);
        if let Some(album) = album {
            let mut entries = vec![
                (line("Play", "Enter"), Action::PlayRow(index)),
                (line("Play next", ""), Action::AlbumNext(album)),
                (line("Add to queue", ""), Action::AddAlbum(album)),
            ];
            if !on_artist {
                entries.push((after_gap("All by this artist", ""), Action::ArtistOf(album)));
            }
            self.open_menu(x, y, entries);
        } else if let Some(song) = song.and_then(|song| self.library.song(song)) {
            self.song_menu(Action::PlayRow(index), song.id, song.album, x, y);
        } else {
            self.open_menu(x, y, vec![(line("Play", "Enter"), Action::PlayRow(index))]);
        }
    }

    fn song_menu(&self, play: Action, song: SongId, album: AlbumId, x: f32, y: f32) {
        let last = if song.is_online() {
            (after_gap("Start radio", ""), Action::Radio(song))
        } else {
            (after_gap("All by this artist", ""), Action::ArtistOf(album))
        };
        let entries = vec![
            (line("Play", "Enter"), play),
            (line("Play next", ""), Action::PlayNext(song)),
            (line("Add to queue", ""), Action::AddSong(song)),
            last,
        ];
        self.open_menu(x, y, entries);
    }

    pub fn act(self: &Rc<Self>, action: Action) {
        match action {
            Action::PlayRow(index) => self.row_play(index),
            Action::PlayTrack(track) => self.track_play(track),
            Action::PlayNext(song) => self.play_next([song].into()),
            Action::AddSong(song) => self.add_to_queue([song].into()),
            Action::AddAlbum(album) => self.add_to_queue(self.library.album_songs(album)),
            Action::AlbumNext(album) => self.play_next(self.library.album_songs(album)),
            Action::ArtistOf(album) => {
                if let Some(album) = self.library.album(album) {
                    self.go(Page::Artist(album.artist_id));
                }
            }
            Action::Radio(song) => self.send(Command::PlayRadio(song)),
            Action::Full => self.set_full(true),
            Action::Compact => self.set_compact(true),
            Action::Reduced => {
                self.change(|s| s.motion = if s.motion == Motion::Less { Motion::System } else { Motion::Less });
                self.say(if self.reduced.get() { "Less movement." } else { "Movement as in Windows." });
            }
            Action::ChooseFolder => self.choose_folder(),
            Action::Rescan => self.library.manage(LibraryCommand::Rescan),
            Action::Go(page) => self.go(page),
            Action::Send(command) => self.send(command),
            Action::Shuffle => {
                let on = !self.snapshot.borrow().shuffle;
                self.send(Command::SetShuffle(on));
                self.say(if on { "Shuffle is on." } else { "Shuffle is off." });
            }
            Action::Queue => self.toggle_queue(),
            Action::View => {
                self.go(Page::Albums);
                self.switch_view();
            }
            Action::Look(appearance) => self.change(|s| s.appearance = appearance),
            Action::Setting(group) => self.open_setting(group),
            Action::Sort(sort) => self.sort_by(sort),
            Action::Column(number) => self.change(|s| {
                let c = &mut s.song_columns;
                let column = match number {
                    0 => &mut c.number,
                    1 => &mut c.artist,
                    2 => &mut c.album,
                    3 => &mut c.year,
                    _ => &mut c.time,
                };
                *column = !*column;
            }),
            Action::Chosen(what) => self.selection_act(what),
        }
    }

    /// Something was dragged and let go. Only the Stage takes it.
    fn dropped(self: &Rc<Self>, index: usize, track: i32) {
        let ui = self.ui();
        let size = self.window.window().size().to_logical(self.window.window().scale_factor());
        let over_stage = if size.width < 900.0 {
            ui.get_drag_y() > size.height - 88.0
        } else {
            ui.get_drag_x() < self.window.get_column()
        };
        if !over_stage {
            return;
        }
        let state = self.collection.borrow();
        let id = state.album_at(index).map(|id| id.0).or(state.song_at(index).map(|id| id.0));
        let chosen = track < 0 && id.is_some_and(|id| state.selection.has(id));
        let songs: Arc<[SongId]> = if chosen {
            self.chosen_songs()
        } else if track >= 0 {
            state.track_at(track as usize).map(|(_, song)| song).into_iter().collect()
        } else if let Some(album) = state.album_at(index) {
            self.library.album_songs(album)
        } else {
            state.song_at(index).into_iter().collect()
        };
        drop(state);
        self.play_next(songs);
    }

    // ---- Queue ---------------------------------------------------------------------------------

    pub fn toggle_queue(self: &Rc<Self>) {
        let open = !self.ui().get_queue_open();
        self.ui().set_queue_open(open);
        self.show_queue(true);
    }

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
        let mut lines = Vec::new();
        let mut y = 0.0;
        let mut push = |line: QueueLine| {
            let height = if line.header { QUEUE_HEADER } else { QUEUE_ROW };
            lines.push(QueueLine { y, ..line });
            y += height;
        };
        let header = |title: String| QueueLine { header: true, title: title.into(), ..QueueLine::default() };
        let row = |id: EntryId, song: SongId, playing: bool| {
            let song = self.library.song(song)?;
            Some(QueueLine {
                id: slint::format!("{}", id.0),
                title: song.title.as_ref().into(),
                note: song.artist.as_ref().into(),
                time: text::clock(song.length).into(),
                playing,
                ..QueueLine::default()
            })
        };
        if let Some(current) = new.current {
            push(header("Now".into()));
            row(current.id, current.song, true).map(&mut push);
        }
        let mut group = None;
        for entry in new.upcoming.iter().take(QUEUE_LINES) {
            if group.replace(entry.origin) != Some(entry.origin) {
                push(header(match entry.origin {
                    Origin::User => "You added".into(),
                    Origin::Album(id) => {
                        format!("From {}", self.library.album(id).map_or("an album".into(), |a| a.title))
                    }
                    Origin::Playlist(id) => {
                        format!("From {}", self.library.playlist(id).map_or("a playlist".into(), |p| p.title))
                    }
                }));
            }
            row(entry.id, entry.song, false).map(&mut push);
        }
        let more = new.upcoming.len().saturating_sub(QUEUE_LINES);
        if more > 0 {
            push(header(format!("and {}", text::count(more, "more song", "more songs"))));
        }
        let count = text::count(new.upcoming.len(), "song", "songs");
        ui.set_queue_note(if new.upcoming.is_empty() { "".into() } else { count.into() });
        ui.set_queue(slint::ModelRc::new(VecModel::from(lines)));
        ui.set_queue_height(y + 16.0);
    }

    // ---- Modes ---------------------------------------------------------------------------------

    pub fn set_reduced(self: &Rc<Self>, reduced: bool) {
        self.reduced.set(reduced);
        self.window.global::<Tokens>().set_reduced(reduced);
        self.atmosphere_tick();
    }

    /// Exchanges the main window for the sleeve on its own, or back.
    pub fn set_compact(self: &Rc<Self>, on: bool) {
        if on == self.compact.borrow().is_some() {
            return;
        }
        if !on {
            let place = self.window.show();
            let Some(compact) = self.compact.take() else { return };
            // Dropped after this event: the callback that led here belongs to it.
            let _ = (place, compact.hide());
            slint::Timer::single_shot(std::time::Duration::ZERO, move || drop(compact));
            self.show_progress();
            return;
        }
        let Ok(compact) = CompactWindow::new() else {
            return self.say("The compact window could not be opened.");
        };
        self.fill_compact(&compact);
        if compact.show().is_err() {
            return self.say("The compact window could not be opened.");
        }
        self.compact.replace(Some(compact));
        let _ = self.window.hide();
    }

    fn fill_compact(self: &Rc<Self>, compact: &CompactWindow) {
        let (from, to) = (self.ui(), compact.global::<Ui>());
        let tokens = compact.global::<Tokens>();
        tokens.set_reduced(self.reduced.get());
        tokens.set_light(self.window.global::<Tokens>().get_light());
        to.set_has_song(from.get_has_song());
        to.set_title(from.get_title());
        to.set_artist(from.get_artist());
        to.set_playing(from.get_playing());
        to.set_progress(from.get_progress());
        to.set_time(from.get_time());
        to.set_length_text(from.get_length_text());
        to.set_cover(from.get_cover());
        to.set_has_cover(from.get_has_cover());
        self.wire_player(&to);
        self.wire_keys(&to);
        to.on_compact(self.on(|app, on: bool| app.set_compact(on)));
        let top = self.on(|app, ()| {
            if let Some(compact) = &*app.compact.borrow() {
                let ui = compact.global::<Ui>();
                ui.set_on_top(!ui.get_on_top());
            }
        });
        to.on_toggle_on_top(move || top(()));
        let drag = self.on(|app, ()| {
            if let Some(compact) = &*app.compact.borrow() {
                use slint::winit_030::WinitWindowAccessor;
                compact.window().with_winit_window(|window| {
                    // Fails only if the button is no longer down; then there is nothing to move.
                    let _ = window.drag_window();
                });
            }
        });
        to.on_compact_drag(move || drag(()));
        let app = Rc::downgrade(self);
        compact.window().on_close_requested(move || {
            if let Some(app) = app.upgrade() {
                app.set_compact(false);
            }
            slint::CloseRequestResponse::KeepWindowShown
        });
    }

    /// Everything the list shows, for the menu key.
    pub fn menu_at_cursor(self: &Rc<Self>) {
        let state = self.collection.borrow();
        let Some(index) = state.cursor.filter(|_| !matches!(state.ids, Ids::Artists(_))) else { return };
        let y = self.window.get_list_y() + state.geometry.y(index) - state.scroll + 40.0;
        let panel = state.panel_top(index) - state.scroll;
        let found = state.track.and_then(|track| Some((track, state.track_at(track)?)));
        drop(state);
        let x = self.window.get_list_x() + 18.0;
        match found {
            Some((track, (album, song))) => {
                let y = self.window.get_list_y() + panel + 40.0;
                self.song_menu(Action::PlayTrack(track), song, album, x + 244.0, y + 66.0 + track as f32 * 32.0);
            }
            None => self.row_menu(index, x, y),
        }
    }
}

fn after_gap(text: &str, keys: &str) -> MenuLine {
    MenuLine { gap: true, ..line(text, keys) }
}

fn line(text: &str, keys: &str) -> MenuLine {
    MenuLine { text: text.into(), keys: keys.into(), checked: false, gap: false }
}
