//! Lyrics in the full Stage: where lines lie, what is sung now, and when to look again.

use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use melofy_api::{Command, Lyrics, PositionRef, Rgb, SongId, Timing};
use slint::{ComponentHandle, Model, SharedString, TimerMode, VecModel};

use crate::app::App;
use crate::atmosphere::Atmosphere;
use crate::clock::{Clock, Seldom};
use crate::timeline::{Due, due};
use crate::worker::Job;
use crate::{LyricLine, LyricWord, Ui, text};

/// Space between two lines; about 0.8 of the small text, so that lines read as separate.
const GAP: f32 = 22.0;
/// The current line stands a little above the middle, because more follows than came before.
const ANCHOR: f32 = 0.34;
/// Lines shown after the current one.
const COMING: usize = 3;

#[derive(Default)]
pub struct LyricState {
    song: Option<SongId>,
    lyrics: Option<Arc<Lyrics>>,
    lines: Rc<VecModel<LyricLine>>,
    words: Rc<VecModel<LyricWord>>,
    heights: Vec<f32>,
    current_height: f32,
    /// Part of the current line's words that are sung, for a line taller than the view.
    through: f32,
    view: (f32, f32),
    due: Due,
    free: bool,
    atmosphere: Option<Atmosphere>,
    /// Seconds the fields have drifted; stands still while they do.
    drift: f32,
    look: Seldom,
    /// When the current line last changed.
    changed: Option<Instant>,
}

impl LyricState {
    fn timed(&self) -> bool {
        self.lyrics.as_ref().is_some_and(|lyrics| lyrics.timing != Timing::None)
    }

    /// What the full Stage is doing, for the frame log.
    pub fn doing(&self) -> &'static str {
        // The change of lines takes `Tokens.grow`, 300 ms; a little more for its last pictures.
        if self.changed.is_some_and(|at| at.elapsed() < Duration::from_millis(350)) {
            "change"
        } else if self.due.part.is_some() {
            "word"
        } else {
            "rest"
        }
    }

    fn head(&self) -> f32 {
        if self.timed() { self.view.1 * ANCHOR } else { 24.0 }
    }

    /// Moves every line to its place and returns the offset that centres the current one.
    fn arrange(&self) -> (f32, f32) {
        let mut y = self.head();
        let mut anchor = y;
        for index in 0..self.lines.row_count() {
            let Some(mut line) = self.lines.row_data(index) else { continue };
            let far = match self.due.line {
                Some(current) => index + 1 < current || index > current + COMING,
                None => index > COMING,
            };
            if line.y != y || line.far != far {
                (line.y, line.far) = (y, far);
                self.lines.set_row_data(index, line);
            }
            let current = self.due.line == Some(index) && self.timed();
            if current {
                anchor = y;
            }
            let own = self.heights.get(index).copied().unwrap_or(0.0);
            y += if current { self.current_height.max(own) } else { own } + GAP;
        }
        // Room below, so that the last line can also reach the anchor.
        let total = y + if self.timed() { self.view.1 * (1.0 - ANCHOR) } else { 24.0 };
        (total, self.head() - anchor - self.lift())
    }

    /// How far the current line must rise above its usual place to be seen to its end.
    fn lift(&self) -> f32 {
        if !self.timed() || self.due.line.is_none() || self.view.1 <= 0.0 {
            return 0.0;
        }
        let missing = (self.current_height + GAP - (self.view.1 - self.head())).max(0.0);
        // A line taller than the view starts at the top and then follows its words.
        let most = (self.head() - GAP).max(0.0);
        missing.min(most) + (missing - most).max(0.0) * self.through
    }
}

impl App {
    pub fn wire_lyrics(self: &Rc<Self>, ui: &Ui) {
        let state = self.lyrics.borrow();
        ui.set_lyric_lines(state.lines.clone().into());
        ui.set_lyric_words(state.words.clone().into());
        drop(state);
        let measured = self.on(|app, (index, height, current): (i32, f32, bool)| {
            let mut state = app.lyrics.borrow_mut();
            if current {
                state.current_height = height;
            } else if let Some(own) = state.heights.get_mut(index.max(0) as usize) {
                *own = height;
            }
            drop(state);
            app.arrange_lyrics();
        });
        ui.on_lyric_measured(move |index, height, current| measured((index, height, current)));
        let viewport = self.on(|app, view: (f32, f32)| {
            app.lyrics.borrow_mut().view = view;
            app.arrange_lyrics();
        });
        ui.on_lyric_viewport(move |width, height| viewport((width, height)));
        ui.on_lyric_jump(self.on(|app, index: i32| {
            let start = app.lyrics.borrow().lyrics.as_ref().and_then(|l| Some(l.lines.get(index as usize)?.start));
            if let Some(start) = start {
                app.send(Command::SeekTo(start));
                app.follow_lyrics();
            }
        }));
        ui.on_lyric_scrolled(self.on(|app, _: f32| {
            let mut state = app.lyrics.borrow_mut();
            if state.timed() && !state.free {
                state.free = true;
                drop(state);
                app.ui().set_following(false);
            }
        }));
        let follow = self.on(|app, ()| app.follow_lyrics());
        ui.on_lyric_follow(move || follow(()));
    }

    fn follow_lyrics(self: &Rc<Self>) {
        self.lyrics.borrow_mut().free = false;
        self.ui().set_following(true);
        self.arrange_lyrics();
    }

    fn arrange_lyrics(&self) {
        let state = self.lyrics.borrow();
        let (total, offset) = state.arrange();
        let free = state.free;
        drop(state);
        let ui = self.ui();
        ui.set_lyric_height(total);
        if !free {
            ui.set_lyric_offset(offset);
            ui.set_lyric_serial(ui.get_lyric_serial() + 1);
        }
    }

    pub fn lyrics_for_song(self: &Rc<Self>) {
        let song = self.playing_song();
        {
            let mut state = self.lyrics.borrow_mut();
            if state.song == song {
                return;
            }
            state.song = song;
        }
        match song {
            Some(song) => self.work(Job::Lyrics(song)),
            None => self.show_lyrics(None),
        }
    }

    pub fn lyrics_arrived(self: &Rc<Self>, song: SongId, lyrics: Option<Arc<Lyrics>>) {
        if self.lyrics.borrow().song == Some(song) {
            self.show_lyrics(lyrics);
        }
    }

    fn show_lyrics(self: &Rc<Self>, lyrics: Option<Arc<Lyrics>>) {
        let ui = self.ui();
        let timing = lyrics.as_ref().map_or(0, |lyrics| match lyrics.timing {
            Timing::None => 1,
            Timing::Line => 2,
            Timing::Word => 3,
        });
        let mut state = self.lyrics.borrow_mut();
        let lines: Vec<LyricLine> = lyrics
            .iter()
            .flat_map(|l| &l.lines)
            .map(|line| LyricLine { text: line.text.as_str().into(), y: 0.0, far: true })
            .collect();
        state.heights = vec![0.0; lines.len()];
        (state.lyrics, state.due, state.free) = (lyrics, Due::default(), false);
        let (model, words) = (state.lines.clone(), state.words.clone());
        drop(state);
        // Without a borrow: new rows report their height at once.
        words.set_vec(Vec::new());
        ui.set_lyric_current(-1);
        ui.set_lyric_timing(timing);
        ui.set_following(true);
        model.set_vec(lines);
        self.arrange_lyrics();
        self.hum(self.now());
        self.lyrics_tick();
        self.atmosphere_tick();
    }

    fn now(&self) -> Duration {
        self.snapshot.borrow().position.now()
    }

    /// Brings the full Stage to the audible position and sets the time for the next look.
    pub fn lyrics_tick(self: &Rc<Self>) {
        self.timers.lyrics.stop();
        let ui = self.ui();
        if !ui.get_full() {
            return;
        }
        let position: PositionRef = self.snapshot.borrow().position;
        let now = position.now();
        let (new, line_changed, moved) = {
            let mut state = self.lyrics.borrow_mut();
            let Some(lyrics) = state.lyrics.clone().filter(|l| l.timing != Timing::None) else { return };
            let new = due(&lyrics, now);
            let old = std::mem::replace(&mut state.due, new);
            let line_changed = old.line != new.line;
            if line_changed {
                state.changed = Some(Instant::now());
                let line = new.line.map(|index| &lyrics.lines[index]);
                ui.set_lyric_rtl(line.is_some_and(|line| text::right_to_left(&line.text)));
                let words = line.map_or(&[][..], |line| &line.words);
                state.words.set_vec(
                    words
                        .iter()
                        .map(|word| LyricWord {
                            text: word.text.trim().into(),
                            space: word.text.ends_with(char::is_whitespace),
                            state: 0,
                        })
                        .collect::<Vec<_>>(),
                );
            }
            let through = new.word as f32 / state.words.row_count().max(1) as f32;
            let moved = through != state.through && state.current_height > state.view.1;
            state.through = through;
            for index in 0..state.words.row_count() {
                let Some(mut word) = state.words.row_data(index) else { continue };
                let phase = if index < new.word { 2 } else { i32::from(index == new.word && new.part.is_some()) };
                if word.state != phase {
                    word.state = phase;
                    state.words.set_row_data(index, word);
                }
            }
            (new, line_changed, moved)
        };
        ui.set_word_progress(new.part.unwrap_or(0.0));
        if line_changed {
            // Words without times inside a word-timed file: the whole line counts as sung.
            ui.set_lyric_current(new.line.map_or(-1, |index| index as i32));
            self.arrange_lyrics();
        } else if moved {
            self.arrange_lyrics();
        }
        if !position.running {
            return;
        }
        if let Some(clock) = &*self.clock.borrow() {
            clock.rest(new.part.is_none());
            if new.part.is_some() {
                return;
            }
        }
        let wait = match new.next {
            _ if self.was_hidden.get() => Duration::from_secs(1),
            // Only without a clock: before it starts, and on systems other than Windows.
            _ if new.part.is_some() => Duration::from_millis(16),
            Some(next) => next.saturating_sub(now) + Duration::from_millis(1),
            None => return,
        };
        let again = self.on(|app, ()| app.lyrics_tick());
        self.timers.lyrics.start(TimerMode::SingleShot, wait, move || again(()));
    }

    /// Starts or ends the clock, whichever fits what is on the screen now.
    fn keep_time(self: &Rc<Self>) {
        self.timers.atmosphere.stop();
        let ui = self.ui();
        let timing = ui.get_lyric_timing();
        let moving = ui.get_full()
            && self.snapshot.borrow().position.running
            && (timing == 3 || timing != 0 && !self.reduced.get());
        self.was_hidden.set(moving && self.hidden());
        if !moving || self.was_hidden.get() {
            if self.clock.take().is_some() {
                self.show_progress();
            }
            if moving {
                let again = self.on(|app, ()| {
                    app.keep_time();
                    app.lyrics_tick();
                });
                self.timers.atmosphere.start(TimerMode::SingleShot, Duration::from_secs(1), move || again(()));
            }
            return;
        }
        #[cfg(windows)]
        {
            let Some(window) = crate::window::handle(self.window.window()) else { return };
            let monitor = melofy_platform::display::monitor_of(window);
            if self.clock.borrow().as_ref().is_some_and(|clock| clock.monitor == monitor) {
                return;
            }
            let rate = crate::window::refresh_rate(self.window.window()).unwrap_or(60.0);
            let background = self.options.test.atmosphere_fps;
            let picture = |background| crate::app::post(move |app| app.picture(background));
            *self.clock.borrow_mut() = Clock::start(window, rate, background, picture);
        }
    }

    /// One beat of the clock. Background and words move together, so they share one drawing.
    fn picture(self: &Rc<Self>, background: bool) {
        let look = self.lyrics.borrow_mut().look.now();
        if look {
            self.keep_time();
        }
        match &*self.clock.borrow() {
            Some(clock) => clock.begun(),
            None => return,
        }
        if background {
            self.set_progress();
            if !self.reduced.get() {
                self.move_atmosphere(1.0 / self.options.test.atmosphere_fps as f32);
            }
        }
        if self.lyrics.borrow().due.part.is_some() {
            self.lyrics_tick();
        }
    }

    /// The current line at the foot of the column. Follows the four steps of the progress line.
    pub fn hum(&self, now: Duration) {
        let ui = self.ui();
        let state = self.lyrics.borrow();
        let timed = state.lyrics.as_ref().filter(|lyrics| lyrics.timing != Timing::None);
        let mut sung = String::new();
        let mut rest = String::new();
        let mut next = "";
        if let Some(lyrics) = timed {
            let due = due(lyrics, now);
            if let Some(line) = due.line.map(|index| &lyrics.lines[index]) {
                if line.words.is_empty() {
                    sung.push_str(&line.text);
                }
                let done = due.word + usize::from(due.part.is_some());
                for (index, word) in line.words.iter().enumerate() {
                    if index < done { sung.push_str(&word.text) } else { rest.push_str(&word.text) }
                }
            }
            let following = due.line.map_or(0, |index| index + 1);
            next = lyrics.lines.get(following).map_or("", |line| line.text.as_str());
        }
        ui.set_hum_sung(sung.into());
        ui.set_hum_rest(rest.into());
        ui.set_hum_next(SharedString::from(next));
    }

    pub fn new_atmosphere(self: &Rc<Self>, fields: [Rgb; 3]) {
        self.lyrics.borrow_mut().atmosphere = Some(Atmosphere::new(fields));
        self.ui().set_has_atmosphere(false);
        self.atmosphere_tick();
    }

    /// Draws the colour fields once and lets the clock move them, if they may move.
    pub fn atmosphere_tick(self: &Rc<Self>) {
        self.move_atmosphere(0.0);
        self.keep_time();
    }

    fn move_atmosphere(&self, seconds: f32) {
        let ui = self.ui();
        if !ui.get_full() || ui.get_lyric_timing() == 0 {
            return;
        }
        let mut state = self.lyrics.borrow_mut();
        state.drift += seconds;
        let drift = state.drift;
        let Some(atmosphere) = &mut state.atmosphere else { return };
        if let Some(image) = atmosphere.draw(drift) {
            ui.set_atmosphere(image);
            ui.set_has_atmosphere(true);
        }
    }
}
