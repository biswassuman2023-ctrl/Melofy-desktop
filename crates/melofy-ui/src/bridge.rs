//! Player snapshots to properties, and the progress line.

use std::rc::Rc;
use std::time::Duration;

use melofy_api::{Command, LibraryCommand, PlayState, Repeat};
use slint::{ComponentHandle, SharedString, TimerMode};

use crate::app::{App, Undo, post};
use crate::{Ui, text};

/// Four updates per second at most: a second of music is then never shown late by more than
/// a quarter, and the whole window is drawn four times instead of sixty.
const PROGRESS_STEP: Duration = Duration::from_millis(250);

impl App {
    pub fn wire_player(self: &Rc<Self>, ui: &Ui) {
        let send = |command: Command| self.on(move |app, ()| app.send(command.clone()));
        let (toggle, next, previous) = (send(Command::TogglePlay), send(Command::Next), send(Command::Previous));
        ui.on_toggle_play(move || toggle(()));
        ui.on_next(move || next(()));
        ui.on_previous(move || previous(()));
        let shuffle = self.on(|app, ()| app.send(Command::SetShuffle(!app.snapshot.borrow().shuffle)));
        ui.on_toggle_shuffle(move || shuffle(()));
        let repeat = self.on(|app, ()| {
            app.send(Command::SetRepeat(match app.snapshot.borrow().repeat {
                Repeat::Off => Repeat::All,
                Repeat::All => Repeat::One,
                Repeat::One => Repeat::Off,
            }))
        });
        ui.on_cycle_repeat(move || repeat(()));
        ui.on_seek(self.on(|app, at: f32| {
            let length = app.snapshot.borrow().song.as_ref().map(|song| song.length);
            if let Some(length) = length {
                app.send(Command::SeekTo(length.mul_f32(at.clamp(0.0, 1.0))));
            }
        }));
        ui.on_seek_by(self.on(|app, seconds| app.send(Command::SeekBy(seconds))));
        ui.on_set_volume(self.on(|app, volume: f32| app.send(Command::SetVolume(volume.clamp(0.0, 1.0)))));
    }

    /// Asks the core to call back. Many changes in one moment become one refresh.
    pub fn follow_player(self: &Rc<Self>) {
        use std::sync::atomic::{AtomicBool, Ordering};
        static WAITING: AtomicBool = AtomicBool::new(false);
        self.player.on_change(Box::new(|| {
            if !WAITING.swap(true, Ordering::AcqRel) {
                post(|app| {
                    WAITING.store(false, Ordering::Release);
                    app.refresh();
                });
            }
        }));
        self.show_player(true);
        self.show_queue(true);
    }

    fn refresh(self: &Rc<Self>) {
        self.show_player(false);
        self.show_queue(false);
    }

    fn show_player(self: &Rc<Self>, first: bool) {
        let new = self.player.player();
        let old = self.snapshot.replace(new.clone());
        if !first && old.version == new.version {
            return;
        }
        let song_changed = first || old.song.as_ref().map(|s| s.id) != new.song.as_ref().map(|s| s.id);
        self.each_ui(|ui| {
            ui.set_playing(matches!(new.state, PlayState::Playing | PlayState::Buffering));
            ui.set_buffering(new.state == PlayState::Buffering);
            ui.set_volume(new.volume);
            ui.set_shuffle(new.shuffle);
            ui.set_repeat(match new.repeat {
                Repeat::Off => 0,
                Repeat::All => 1,
                Repeat::One => 2,
            });
            ui.set_repeat_text(text::repeat(new.repeat).into());
            if !song_changed {
                return;
            }
            ui.set_has_song(new.song.is_some());
            let Some(song) = &new.song else {
                ui.set_title("Nothing playing".into());
                ui.set_artist("Pick a song to start".into());
                ui.set_length_text("0:00".into());
                return;
            };
            ui.set_title(song.title.as_ref().into());
            ui.set_artist(song.artist.as_ref().into());
            ui.set_length_text(text::clock(song.length).into());
            ui.set_length_seconds(song.length.as_secs_f32().max(1.0));
            ui.set_song_key(slint::format!("{}", song.id.0));
        });
        if first || old.song.is_some() != new.song.is_some() {
            self.show_side(self.usual_side());
        }
        if new.state == PlayState::Playing
            && let Some(song) = &new.song
        {
            self.remember_song(song);
            if self.heard.replace(Some(song.id)) != Some(song.id) {
                self.library.manage(LibraryCommand::Heard(song.id));
            }
        }
        if song_changed {
            self.desk_song();
            self.cover_for_song();
            self.lyrics_for_song();
            self.mark_playing();
        }
        self.ask_for_lyrics();
        if let Some(notice) = &new.notice
            && notice.serial != self.notice_seen.replace(notice.serial)
        {
            self.say(text::notice(notice));
        }
        self.show_timer();
        self.show_progress();
        self.lyrics_tick();
        self.keep_time();
    }

    /// A quiet message, gone after five seconds.
    pub fn say(self: &Rc<Self>, message: impl Into<SharedString>) {
        self.tell(message.into(), None);
    }

    /// The same with a way back, which needs a little more time to be found.
    pub fn say_undo(self: &Rc<Self>, message: impl Into<SharedString>, undo: Undo) {
        self.tell(message.into(), Some(undo));
    }

    fn tell(self: &Rc<Self>, message: SharedString, undo: Option<Undo>) {
        let ui = self.ui();
        ui.set_notice(message);
        let (action, seconds) = match undo {
            None => ("", 5),
            Some(Undo::Update) => ("Update", 20),
            Some(_) => ("Undo", 9),
        };
        ui.set_notice_action(action.into());
        let time = Duration::from_secs(seconds);
        self.undo.replace(undo);
        let clear = self.on(|app, ()| app.hush());
        self.timers.notice.start(TimerMode::SingleShot, time, move || clear(()));
    }

    fn hush(&self) {
        self.undo.take();
        self.ui().set_notice(SharedString::new());
        self.ui().set_notice_action(SharedString::new());
    }

    pub fn take_back(self: &Rc<Self>) {
        let undo = self.undo.take();
        self.hush();
        match undo {
            Some(Undo::Recent(recent)) => {
                self.keep_recent(recent);
                self.recent_changed();
            }
            Some(Undo::History) => self.library.manage(LibraryCommand::UndoHistory),
            Some(Undo::Playlist) => self.library.manage(LibraryCommand::UndoPlaylist),
            Some(Undo::Update) => self.install_update(),
            Some(Undo::Queue) => self.send(Command::UndoQueue),
            Some(Undo::Folder(folder)) => self.library.manage(LibraryCommand::AddFolder(folder)),
            None => {}
        }
    }

    /// Sets the progress line and the clock, only if a pixel or a second changed, and wakes up
    /// again only while the song runs and the window can be seen.
    pub fn show_progress(self: &Rc<Self>) {
        let runs = if self.clock.borrow().as_ref().is_some_and(|clock| !clock.resting()) {
            self.progress_due.set(true);
            true
        } else {
            self.set_progress()
        };
        if !runs {
            return self.timers.progress.stop();
        }
        let wait = if self.hidden() { Duration::from_secs(1) } else { PROGRESS_STEP };
        let again = self.on(|app, ()| app.show_progress());
        self.timers.progress.start(TimerMode::SingleShot, wait, move || again(()));
    }

    /// False if the progress stands still.
    pub fn set_progress(&self) -> bool {
        self.desk_position();
        let snapshot = self.snapshot.borrow().clone();
        let length = snapshot.song.as_ref().map_or(Duration::ZERO, |song| song.length);
        let now = snapshot.position.now().min(length);
        let width = self.window.get_progress_width() * self.window.window().scale_factor();
        let steps = width.max(1.0).round();
        let part = if length.is_zero() { 0.0 } else { now.as_secs_f32() / length.as_secs_f32() };
        let part = (part * steps).floor() / steps;
        let clock: SharedString = text::clock(now).into();
        // Setting an equal value does not cause a frame: Slint compares it.
        self.each_ui(|ui| {
            ui.set_progress(part);
            ui.set_time(clock.clone());
        });
        snapshot.position.running && !length.is_zero()
    }
}
