//! Melofy as a part of Windows: media keys, the icon beside the clock, closing and opening the
//! window, starting with Windows, and the size of everything.

use std::rc::Rc;
use std::time::Duration;

use melofy_api::{AlbumId, Command, Cover, Settings, Sleep, SleepTimer, StartPage, ZOOMS};
use slint::{CloseRequestResponse, ComponentHandle};

use crate::Ui;
use crate::app::{App, post};
use crate::collection::Page;

/// The name of the line in the registry.
#[cfg(windows)]
const AUTOSTART: &str = "Melofy";
/// Sizes in the settings, and the steps of Ctrl with + and -.
pub const SIZES: [f32; 6] = [0.8, 0.9, 1.0, 1.1, 1.25, 1.5];
pub const RATES: [f32; 6] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0];
/// Side of the picture in the media controls of Windows.
pub const CARD: u32 = 160;
/// Windows does not count on by itself, so it hears the place again after this time.
#[cfg(windows)]
const TELL: Duration = Duration::from_secs(5);

#[cfg(windows)]
#[derive(Default)]
pub struct DeskState {
    presence: Option<melofy_platform::presence::Presence>,
    /// When Windows heard the place of the song, and what it heard.
    told: Option<(std::time::Instant, bool, Duration, f32)>,
    /// The window was shown once.
    opened: bool,
}

/// The nearest entry of a list of numbers.
pub fn nearest(list: &[f32], value: f32) -> usize {
    let far = |at: &usize| (list[*at] - value).abs();
    (0..list.len()).min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or(0)
}

/// "In 23 minutes", or what else ends the music.
pub fn rest(timer: SleepTimer) -> String {
    match timer {
        SleepTimer::EndOfSong => "after this song".into(),
        SleepTimer::At(at) => {
            let minutes = at.saturating_duration_since(std::time::Instant::now()).as_secs().div_ceil(60);
            if minutes == 1 { "in 1 minute".into() } else { format!("in {minutes} minutes") }
        }
    }
}

/// A picture file of the simplest kind that Windows reads: BMP with 24 bits, from bottom to top.
pub fn bitmap(cover: &Cover) -> Vec<u8> {
    let side = cover.side as usize;
    // Each line ends at a multiple of four bytes.
    let line = (side * 3).next_multiple_of(4);
    let size = 54 + line * side;
    let mut file = Vec::with_capacity(size);
    file.extend(b"BM");
    for number in [size as u32, 0, 54, 40, cover.side, cover.side] {
        file.extend(number.to_le_bytes());
    }
    file.extend([1, 0, 24, 0]);
    file.extend([0; 24]);
    for row in cover.rgba.chunks_exact(side * 4).rev() {
        file.extend(row.chunks_exact(4).flat_map(|pixel| [pixel[2], pixel[1], pixel[0]]));
        file.resize(file.len() + line - side * 3, 0);
    }
    file
}

impl App {
    // ---- The window ------------------------------------------------------------------------------

    /// Shows the window for the first time, or again.
    pub fn open_window(self: &Rc<Self>) -> crate::Result<()> {
        #[cfg(windows)]
        let first = !std::mem::replace(&mut self.desk.borrow_mut().opened, true);
        #[cfg(not(windows))]
        let first = true;
        self.window.show()?;
        if first {
            self.follow_window();
            self.when_ready(|app| {
                app.apply_zoom();
                crate::driver::start(app);
            });
        }
        Ok(())
    }

    /// Closing ends the program, or leaves the music playing.
    pub fn follow_close(self: &Rc<Self>) {
        let app = Rc::downgrade(self);
        self.window.window().on_close_requested(move || {
            let stays = app.upgrade().is_some_and(|app| app.settings.borrow().tray && app.has_tray());
            if !stays {
                // Fails only if the loop has ended already.
                let _ = slint::quit_event_loop();
            }
            CloseRequestResponse::HideWindow
        });
    }

    /// Somebody wants the window: in front, and not as a mini player.
    pub fn call_window(self: &Rc<Self>) {
        self.set_compact(false);
        if self.open_window().is_ok() {
            #[cfg(windows)]
            if let Some(handle) = crate::window::handle(self.window.window()) {
                melofy_platform::window::bring_to_front(handle);
            }
            self.show_progress();
            self.lyrics_tick();
        }
    }

    /// The place where the window opens.
    pub fn start_page(&self) {
        let page = match self.settings.borrow().start_page {
            StartPage::Home if self.library.online().is_some() => Page::Online,
            StartPage::Home | StartPage::Albums => Page::Albums,
            StartPage::Songs => Page::Songs,
            StartPage::Artists => Page::Artists,
            StartPage::Playlists => Page::Playlists,
        };
        self.collection.borrow_mut().page = page;
    }

    // ---- Size ------------------------------------------------------------------------------------

    /// The size of everything is the scale of the screen times the wish of the user.
    pub fn apply_zoom(self: &Rc<Self>) {
        use slint::winit_030::WinitWindowAccessor;
        if self.options.test.scale_factor.is_some() {
            return;
        }
        let window = self.window.window();
        let Some(screen) = window.with_winit_window(|window| window.scale_factor() as f32) else { return };
        let zoom = self.settings.borrow().zoom.clamp(*ZOOMS.start(), *ZOOMS.end());
        let factor = screen * zoom;
        if (window.scale_factor() - factor).abs() < 0.001 {
            return;
        }
        let size = window.size();
        window.dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged { scale_factor: factor });
        let logical = size.to_logical(factor);
        window.dispatch_event(slint::platform::WindowEvent::Resized { size: logical });
        self.frame_regions();
        self.ask_small();
        self.ask_large();
        self.load_list(true);
        self.show_settings();
    }

    pub fn zoom(self: &Rc<Self>, step: i32) {
        let at = nearest(&SIZES, self.settings.borrow().zoom) as i32 + step;
        let size = if step == 0 { 1.0 } else { SIZES[at.clamp(0, SIZES.len() as i32 - 1) as usize] };
        self.change(|s| s.zoom = size);
        self.say(slint::format!("Size {} %.", (size * 100.0).round()));
    }

    // ---- Sleep timer -----------------------------------------------------------------------------

    pub fn sleep(self: &Rc<Self>, sleep: Option<Sleep>) {
        self.say(match &sleep {
            None => "The music goes on.".to_string(),
            Some(Sleep::EndOfSong) => "The music stops after this song.".into(),
            Some(Sleep::After(time)) => format!("The music stops in {} minutes.", time.as_secs() / 60),
        });
        self.send(Command::Sleep(sleep));
    }

    /// The button with the clock: lit while a timer runs or the speed is not the usual one.
    pub fn show_timer(&self) {
        let (sleep, speed) = (self.snapshot.borrow().sleep, self.settings.borrow().speed);
        self.ui().set_timer_on(sleep.is_some() || speed != 1.0);
    }

    // ---- Settings that concern Windows and the player --------------------------------------------

    /// Hands what has changed to the player, the online library and Windows.
    pub fn pass_on(self: &Rc<Self>, old: &Settings, new: &Settings) {
        self.send(Command::Configure(Box::new(new.clone())));
        if old.hide_explicit != new.hide_explicit {
            self.library.manage(melofy_api::LibraryCommand::HideExplicit(new.hide_explicit));
            self.load_list(true);
        }
        if old.online_lyrics != new.online_lyrics {
            self.library.manage(melofy_api::LibraryCommand::OnlineLyrics(new.online_lyrics));
            self.look_for_lyrics();
        }
        if old.keep_history != new.keep_history {
            self.library.manage(melofy_api::LibraryCommand::KeepHistory(new.keep_history));
        }
        if let Some(extras) = &self.extras {
            extras.configure(new);
        }
        if old.look_for_updates != new.look_for_updates {
            self.plan_updates(crate::updates::SOON);
        }
        if (old.theme, &old.own_colour) != (new.theme, &new.own_colour) {
            self.theme_changed();
        }
        if old.mini_strip != new.mini_strip
            && let Some(compact) = &*self.compact.borrow()
        {
            compact.global::<Ui>().set_mini_strip(new.mini_strip);
        }
        if old.zoom != new.zoom {
            self.apply_zoom();
        }
        #[cfg(windows)]
        {
            if old.tray != new.tray {
                self.show_tray();
            }
            // Pictures and tests must not touch the registry of the user.
            if old.autostart != new.autostart && self.options.key.is_some() {
                let set = melofy_platform::autostart::set(AUTOSTART, new.autostart, "--tray");
                if set.is_err() {
                    self.say("Windows did not accept this.");
                }
            }
        }
        self.show_timer();
    }

    // ---- Media controls and the icon beside the clock --------------------------------------------

    #[cfg(windows)]
    pub fn start_desk(self: &Rc<Self>) {
        use melofy_platform::presence::Presence;
        let Some(key) = &self.options.key else { return };
        // Called from inside a window procedure, so the wish waits for the event loop.
        let presence = Presence::create(key, |wish| post(move |app| app.wished(wish)));
        self.desk.borrow_mut().presence = presence.ok();
        self.show_tray();
    }

    #[cfg(not(windows))]
    pub fn start_desk(self: &Rc<Self>) {}

    #[cfg(windows)]
    fn has_tray(&self) -> bool {
        self.desk.borrow().presence.is_some()
    }

    #[cfg(not(windows))]
    fn has_tray(&self) -> bool {
        false
    }

    /// Who starts Melofy without a window needs the icon to find it again.
    #[cfg(windows)]
    fn show_tray(&self) {
        if let Some(presence) = &self.desk.borrow().presence {
            presence.set_tray(self.settings.borrow().tray || self.options.tray);
        }
    }

    #[cfg(windows)]
    fn wished(self: &Rc<Self>, wish: melofy_platform::presence::Wish) {
        use melofy_platform::presence::Wish;
        let send = |command| self.send(command);
        match wish {
            Wish::Show => self.call_window(),
            Wish::Play => send(Command::Play),
            Wish::Pause => send(Command::Pause),
            Wish::Toggle => send(Command::TogglePlay),
            Wish::Next => send(Command::Next),
            Wish::Previous => send(Command::Previous),
            Wish::SeekTo(place) => send(Command::SeekTo(place)),
            Wish::Quit => {
                let _ = slint::quit_event_loop();
            }
        }
    }

    /// Tells Windows which song plays.
    #[cfg(windows)]
    pub fn desk_song(&self) {
        let mut desk = self.desk.borrow_mut();
        desk.told = None;
        let Some(presence) = &desk.presence else { return };
        let snapshot = self.snapshot.borrow();
        let song = snapshot.song.as_ref().map(|song| melofy_platform::presence::Song {
            title: song.title.to_string(),
            artist: song.artist.to_string(),
            album: song.album_title.to_string(),
        });
        presence.set_song(song.as_ref());
        if let Some(song) = &snapshot.song {
            self.work(crate::worker::Job::Card(song.album));
        }
    }

    #[cfg(windows)]
    pub fn card_arrived(&self, album: AlbumId, file: &[u8]) {
        if self.playing_album() == Some(album)
            && let Some(presence) = &self.desk.borrow().presence
        {
            presence.set_picture(file);
        }
    }

    /// Tells Windows where the song is: after each change, and every few seconds.
    #[cfg(windows)]
    pub fn desk_position(&self) {
        let mut desk = self.desk.borrow_mut();
        let Some(presence) = &desk.presence else { return };
        let snapshot = self.snapshot.borrow();
        let Some(song) = &snapshot.song else { return };
        let place = snapshot.position;
        let now = place.now();
        let same = desk.told.is_some_and(|(at, running, told, speed)| {
            let expected = if running { told + at.elapsed().mul_f32(speed) } else { told };
            running == place.running
                && speed == place.speed
                && expected.abs_diff(now) < Duration::from_secs(1)
                && (!running || at.elapsed() < TELL)
        });
        if !same {
            presence.set_position(place.running, now, song.length, place.speed);
            desk.told = Some((std::time::Instant::now(), place.running, now, place.speed));
        }
    }

    #[cfg(not(windows))]
    pub fn desk_song(&self) {}
    #[cfg(not(windows))]
    pub fn card_arrived(&self, _album: AlbumId, _file: &[u8]) {}
    #[cfg(not(windows))]
    pub fn desk_position(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_for_windows() {
        let pixel = |red: u8| [red, 2, 3, 255];
        let rgba: Vec<u8> = (1..=9).flat_map(pixel).collect();
        let file = bitmap(&Cover { side: 3, rgba: rgba.into(), fields: [melofy_api::Rgb(0, 0, 0); 3] });
        assert_eq!(file.len(), 54 + 3 * 12);
        assert_eq!(&file[2..6], (file.len() as u32).to_le_bytes());
        // The last line comes first, blue before red, and is filled up to twelve bytes.
        assert_eq!(&file[54..66], [3, 2, 7, 3, 2, 8, 3, 2, 9, 0, 0, 0]);
    }

    #[test]
    fn sizes_go_step_by_step() {
        assert_eq!(nearest(&SIZES, 1.0), 2);
        assert_eq!(nearest(&SIZES, 1.16), 3);
        assert!(SIZES.iter().all(|size| ZOOMS.contains(size)));
        assert!(RATES.iter().all(|rate| melofy_api::SPEEDS.contains(rate)));
    }

    #[test]
    fn the_rest_of_the_timer_in_words() {
        let soon = |seconds| rest(SleepTimer::At(std::time::Instant::now() + Duration::from_secs(seconds)));
        assert_eq!(soon(50), "in 1 minute");
        assert_eq!(soon(29 * 60 + 30), "in 30 minutes");
    }
}
