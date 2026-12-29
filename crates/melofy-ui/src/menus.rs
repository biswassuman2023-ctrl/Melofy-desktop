//! Menus, and the mini player.

use std::rc::Rc;
use std::sync::Arc;

use std::time::Duration;

use melofy_api::{
    AlbumId, Appearance, Command, LibraryCommand, MenuPlace, Motion, Owner, PlaylistId, Side, Sleep, SongId, Sort,
};
use slint::{ComponentHandle, VecModel};

use crate::app::{App, Undo};
use crate::collection::Page;
use crate::search::SORTS;
use crate::worker::Ids;
use crate::{CompactWindow, MenuLine, Tokens, Ui, text};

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
    Side(Side),
    Menu(MenuPlace),
    Look(Appearance),
    /// The settings, at this group.
    Setting(&'static str),
    Sort(Sort),
    Column(usize),
    Sleep(Option<Sleep>),
    Speed(f32),
    /// The size of everything: larger, smaller, or 0 for the usual one.
    Zoom(i32),
    Quit,
    LookForUpdates,
    DeleteList(PlaylistId),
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
        let undo = self.on(|app, ()| app.take_back());
        ui.on_notice_act(move || undo(()));
        let sort = self.on(|app, (x, y): (f32, f32)| {
            let now = app.collection.borrow().sort();
            let entries =
                SORTS.map(|sort| (MenuLine { checked: sort == now, ..line(text::sort(sort), "") }, Action::Sort(sort)));
            app.open_menu(x, y, entries.into());
        });
        ui.on_sort_menu(move |x, y| sort((x, y)));
        let columns = self.on(|app, (x, y): (f32, f32)| {
            let c = app.settings.borrow().song_columns;
            let all = [("Number", c.number), ("Album", c.album), ("Year", c.year), ("Time", c.time)];
            let entry = |(at, (name, on)): (usize, (&str, bool))| {
                (MenuLine { checked: on, ..line(name, "") }, Action::Column(at))
            };
            app.open_menu(x, y, all.into_iter().enumerate().map(entry).collect());
        });
        ui.on_columns_menu(move |x, y| columns((x, y)));
        let timer = self.on(|app, (x, y): (f32, f32)| app.timer_menu(x, y));
        ui.on_timer_menu(move |x, y| timer((x, y)));
        let row = self.on(|app, (index, x, y): (i32, f32, f32)| app.row_menu(index as usize, x, y));
        ui.on_row_menu(move |index, x, y| row((index, x, y)));
        let card = self.on(|app, (shelf, card, x, y): (i32, i32, f32, f32)| {
            match app.card_at(shelf as usize, card as usize) {
                (Some(song), _) => {
                    if let Some(details) = app.library.song(song) {
                        app.song_menu(Action::Radio(song), song, details.album, x, y);
                    }
                }
                (_, Some(playlist)) => {
                    let play = Action::Send(Command::PlayPlaylist { playlist, from: None });
                    app.open_menu(
                        x,
                        y,
                        vec![(line("Play", ""), play), (line("Open", "Enter"), Action::Go(Page::Playlist(playlist)))],
                    );
                }
                _ => {}
            }
        });
        ui.on_card_menu(move |shelf, number, x, y| card((shelf, number, x, y)));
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

    /// When the music stops, and how fast it runs.
    fn timer_menu(&self, x: f32, y: f32) {
        let minutes = |minutes: u64| Action::Sleep(Some(Sleep::After(Duration::from_secs(minutes * 60))));
        let mut entries = vec![
            (line("Stop in 15 minutes", ""), minutes(15)),
            (line("Stop in 30 minutes", ""), minutes(30)),
            (line("Stop in 1 hour", ""), minutes(60)),
            (line("Stop after this song", ""), Action::Sleep(Some(Sleep::EndOfSong))),
        ];
        if let Some(timer) = self.snapshot.borrow().sleep {
            let text = format!("Cancel: stops {}", crate::desk::rest(timer));
            entries.push((line(&text, ""), Action::Sleep(None)));
        }
        let now = self.settings.borrow().speed;
        for (at, rate) in crate::desk::RATES.into_iter().enumerate().filter(|(_, rate)| *rate > 0.5) {
            let text = if rate == 1.0 { "Usual speed".into() } else { format!("Speed {rate}×") };
            let entry = MenuLine { checked: rate == now, gap: at == 1, ..line(&text, "") };
            entries.push((entry, Action::Speed(rate)));
        }
        self.open_menu(x, y, entries);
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
            let mut entries = vec![(line("Play", "Enter"), Action::PlayRow(index))];
            let list = self.collection.borrow().playlist_at(index);
            if let Some(list) = list
                && self.library.online().is_some_and(|online| online.owner(list) == Owner::Here)
            {
                entries.push((after_gap("Delete playlist", ""), Action::DeleteList(list)));
            }
            self.open_menu(x, y, entries);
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
            Action::Side(side) => self.toggle_side(side),
            Action::Menu(place) => self.change(|s| s.menu = place),
            Action::Look(appearance) => self.change(|s| s.appearance = appearance),
            Action::Sleep(sleep) => self.sleep(sleep),
            Action::Speed(speed) => self.change(|s| s.speed = speed),
            Action::Zoom(step) => self.zoom(step),
            Action::Quit => {
                // Fails only if the loop has ended already.
                let _ = slint::quit_event_loop();
            }
            Action::LookForUpdates => {
                self.open_setting("About");
                self.update_act("update look");
            }
            Action::DeleteList(list) => {
                let name = self.library.playlist(list).map(|list| list.title).unwrap_or_default();
                self.library.manage(LibraryCommand::DeletePlaylist(list));
                self.say_undo(format!("{name} is deleted."), Undo::Playlist);
            }
            Action::Setting(group) => self.open_setting(group),
            Action::Sort(sort) => self.sort_by(sort),
            Action::Column(number) => self.change(|s| {
                let c = &mut s.song_columns;
                let column = match number {
                    0 => &mut c.number,
                    1 => &mut c.album,
                    2 => &mut c.year,
                    _ => &mut c.time,
                };
                *column = !*column;
            }),
            Action::Chosen(what) => self.selection_act(what),
        }
    }

    /// Something was dragged and let go. The player and the panel beside the list take it.
    fn dropped(self: &Rc<Self>, index: usize, track: i32) {
        let ui = self.ui();
        if ui.get_drag_y() <= self.window.get_bar_y() && ui.get_drag_x() <= self.window.get_side_x() {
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

    // ---- Modes ---------------------------------------------------------------------------------

    pub fn set_reduced(self: &Rc<Self>, reduced: bool) {
        self.reduced.set(reduced);
        self.window.global::<Tokens>().set_reduced(reduced);
    }

    /// Exchanges the main window for the mini player, or back.
    pub fn set_compact(self: &Rc<Self>, on: bool) {
        if on == self.compact.borrow().is_some() {
            return;
        }
        if !on {
            self.keep_mini_place();
            let place = self.window.show();
            let Some(compact) = self.compact.take() else { return };
            // Dropped after this event: the callback that led here belongs to it.
            let _ = (place, compact.hide());
            slint::Timer::single_shot(std::time::Duration::ZERO, move || drop(compact));
            self.drop_large();
            self.show_progress();
            return;
        }
        let Ok(compact) = CompactWindow::new() else {
            return self.say("The mini player could not be opened.");
        };
        self.fill_compact(&compact);
        let on_top = self.settings.borrow().mini_on_top && !self.options.test.passive;
        compact.global::<Ui>().set_on_top(on_top);
        if compact.show().is_err() {
            return self.say("The mini player could not be opened.");
        }
        self.compact.replace(Some(compact));
        self.show_accent();
        self.restore_mini_place();
        self.mini_line();
        self.ask_large();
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
        to.set_small_cover(from.get_small_cover());
        to.set_backdrop(from.get_backdrop());
        self.wire_player(&to);
        self.wire_keys(&to);
        to.on_compact(self.on(|app, on: bool| app.set_compact(on)));
        let top = self.on(|app, ()| {
            if let Some(compact) = &*app.compact.borrow() {
                let ui = compact.global::<Ui>();
                let on = !ui.get_on_top();
                ui.set_on_top(on);
                app.settings.borrow_mut().mini_on_top = on;
                app.preferences.set(app.settings.borrow().clone());
            }
        });
        to.set_mini_strip(self.settings.borrow().mini_strip);
        let strip = self.on(|app, ()| app.change(|s| s.mini_strip = !s.mini_strip));
        to.on_toggle_strip(move || strip(()));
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

    /// Where the user has left the mini player is where it opens the next time.
    fn keep_mini_place(&self) {
        if self.options.test.passive {
            return;
        }
        let Some(place) = self.compact.borrow().as_ref().map(|compact| compact.window().position()) else { return };
        self.settings.borrow_mut().mini_place = Some((place.x, place.y));
        self.preferences.set(self.settings.borrow().clone());
    }

    fn restore_mini_place(self: &Rc<Self>) {
        use slint::winit_030::WinitWindowAccessor;
        let Some((x, y)) = self.settings.borrow().mini_place.filter(|_| !self.options.test.passive) else { return };
        let compact = self.compact.borrow();
        let Some(window) = compact.as_ref().map(|compact| compact.window()) else { return };
        // The screen on which it was can be gone.
        let seen = window.with_winit_window(|window| {
            window.available_monitors().any(|screen| {
                let (from, size) = (screen.position(), screen.size());
                (from.x..from.x + size.width as i32 - 60).contains(&x)
                    && (from.y..from.y + size.height as i32 - 40).contains(&y)
            })
        });
        if seen == Some(true) {
            window.set_position(slint::PhysicalPosition::new(x, y));
        }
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
