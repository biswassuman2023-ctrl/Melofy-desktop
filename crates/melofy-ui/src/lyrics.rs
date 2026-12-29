//! Lyrics beside the list or in the full player: where lines lie, what is sung now, and when to look again.

use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use melofy_api::{Command, LYRIC_SHIFTS, Lyrics, PlayState, PositionRef, Problem, SongId, Timing};
use slint::{ComponentHandle, Model, TimerMode, VecModel};

use crate::app::App;
use crate::clock::{Clock, Seldom};
use crate::timeline::{Due, due};
use crate::worker::Job;
use crate::{LyricLine, LyricWord, Ui, text};

/// Space between two lines; about 0.8 of the small text, so that lines read as separate.
const GAP: f32 = 22.0;
/// The current line stands a little above the middle, because more follows than came before.
const ANCHOR: f32 = 0.34;
/// One press on "earlier" or "later", in milliseconds. Less is hard to hear.
const SHIFT: i32 = 200;
/// Files answer within this time, and a word about waiting would only flash.
const PATIENCE: Duration = Duration::from_millis(400);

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
    look: Seldom,
    /// When the current line last changed.
    changed: Option<Instant>,
    /// Milliseconds by which these lyrics come later than written.
    shift: i64,
    /// Nobody has looked for them yet, because the song neither plays nor are lyrics in view.
    open: bool,
    /// The last look for them failed.
    failed: bool,
}

/// The place in the written lyrics that belongs to a place in the song.
fn written(heard: Duration, shift: i64) -> Duration {
    let by = Duration::from_millis(shift.unsigned_abs());
    if shift < 0 { heard + by } else { heard.saturating_sub(by) }
}

fn shift_text(ms: i32) -> String {
    match ms {
        0 => "On time".into(),
        _ => format!("{}{:.1} s", if ms < 0 { "−" } else { "+" }, ms.unsigned_abs() as f32 / 1000.0),
    }
}

impl LyricState {
    fn timed(&self) -> bool {
        self.lyrics.as_ref().is_some_and(|lyrics| lyrics.timing != Timing::None)
    }

    /// What the lyrics are doing, for the frame log.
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
            if line.y != y {
                line.y = y;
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
            let state = app.lyrics.borrow();
            let start = state.lyrics.as_ref().and_then(|l| Some(l.lines.get(index as usize)?.start));
            let shift = state.shift;
            drop(state);
            if let Some(start) = start {
                app.send(Command::SeekTo(written(start, -shift)));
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
        ui.on_lyric_shifted(self.on(|app, steps: i32| app.shift_lyrics(steps)));
    }

    /// The name under which the time of this song's lyrics is kept. Lists differ in what else they
    /// say about a song, so only the first part counts.
    fn shift_name(&self) -> Option<String> {
        let name = self.library.lasting_name(self.lyrics.borrow().song?)?;
        name.split('\t').next().map(String::from)
    }

    fn song_shift(&self) -> i32 {
        let Some(name) = self.shift_name() else { return 0 };
        self.settings.borrow().lyric_shifts.iter().find(|(known, _)| *known == name).map_or(0, |(_, ms)| *ms)
    }

    fn shift_lyrics(self: &Rc<Self>, steps: i32) {
        let Some(name) = self.shift_name() else { return };
        let most = (LYRIC_SHIFTS.end() * 1000.0) as i32;
        let ms = (self.song_shift() + steps * SHIFT).clamp(-most, most);
        self.change(|s| {
            s.lyric_shifts.retain(|(known, _)| *known != name);
            if ms != 0 {
                s.lyric_shifts.push((name, ms));
            }
        });
    }

    /// The settings of the lyrics have changed, or another song has come.
    pub fn show_lyric_settings(self: &Rc<Self>) {
        let own = self.song_shift();
        let (all, size) = (self.settings.borrow().lyric_shift, self.settings.borrow().lyric_size);
        let ui = self.ui();
        ui.set_lyric_shift(shift_text(own).into());
        ui.set_lyric_scale(size);
        let shift = i64::from(own) + (all * 1000.0).round() as i64;
        if std::mem::replace(&mut self.lyrics.borrow_mut().shift, shift) != shift {
            self.lyrics_tick();
        }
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
        self.look_for_lyrics();
    }

    /// Asks again, for example after a failure.
    pub fn look_for_lyrics(self: &Rc<Self>) {
        self.timers.looking.stop();
        self.lyrics.borrow_mut().failed = false;
        // Those of the last song must not go on under this one.
        self.show_lyrics(None);
        self.show_lyric_settings();
        let ui = self.ui();
        if self.lyrics.borrow().song.is_none() {
            ui.set_lyric_room(false);
            ui.set_lyric_note("The words appear here while a song plays.".into());
            return;
        }
        ui.set_lyric_note("".into());
        self.lyrics.borrow_mut().open = true;
        self.ask_for_lyrics();
    }

    /// The song of last time is there from the start, but looking for its lyrics can mean a
    /// connection and the memory for it. So this waits until the song plays or somebody looks.
    pub fn ask_for_lyrics(self: &Rc<Self>) {
        let plays = matches!(self.snapshot.borrow().state, PlayState::Playing | PlayState::Buffering);
        let mut state = self.lyrics.borrow_mut();
        let Some(song) = state.song.filter(|_| state.open && (plays || self.lyrics_shown())) else { return };
        state.open = false;
        drop(state);
        self.work(Job::Lyrics(song));
        let still = self.on(|app, ()| app.ui().set_lyric_note("Looking for the words…".into()));
        self.timers.looking.start(TimerMode::SingleShot, PATIENCE, move || still(()));
    }

    pub fn lyrics_arrived(self: &Rc<Self>, song: SongId, found: Result<Option<Arc<Lyrics>>, Problem>) {
        if self.lyrics.borrow().song != Some(song) {
            return;
        }
        self.timers.looking.stop();
        self.lyrics.borrow_mut().failed = found.is_err();
        let note = match &found {
            Err(Problem::Busy) => "The lyrics service wants a break. Open this panel again in a few minutes.",
            Err(_) => "The lyrics could not be loaded. Open this panel again to try once more.",
            Ok(_) if !self.settings.borrow().online_lyrics && self.library.online().is_some() => {
                "There are no lyrics for this song. Looking for them on the internet is off in the settings."
            }
            Ok(_) => "There are no lyrics for this song.",
        };
        let ui = self.ui();
        ui.set_lyric_note(note.into());
        let lyrics = found.ok().flatten();
        // Until now the full player has kept the arrangement of the last song.
        ui.set_lyric_room(lyrics.is_some());
        self.show_lyrics(lyrics);
    }

    /// The lyrics have come into view.
    pub fn retry_lyrics(self: &Rc<Self>) {
        let failed = self.lyrics.borrow().failed;
        if failed && self.lyrics_shown() {
            self.look_for_lyrics();
        }
        self.ask_for_lyrics();
    }

    fn show_lyrics(self: &Rc<Self>, lyrics: Option<Arc<Lyrics>>) {
        let ui = self.ui();
        let timing = lyrics.as_ref().map_or(0, |lyrics| match lyrics.timing {
            Timing::None => 1,
            Timing::Line => 2,
            Timing::Word => 3,
        });
        let source = lyrics.as_ref().map_or("", |lyrics| lyrics.source.as_str());
        ui.set_lyric_credit(if source.is_empty() { "".into() } else { slint::format!("Lyrics from {source}") });
        let mut state = self.lyrics.borrow_mut();
        let lines: Vec<LyricLine> = lyrics
            .iter()
            .flat_map(|l| &l.lines)
            .map(|line| LyricLine { text: line.text.as_str().into(), y: 0.0 })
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
        self.lyrics_tick();
        self.keep_time();
    }

    /// Somebody can see them.
    fn lyrics_shown(&self) -> bool {
        let ui = self.ui();
        ui.get_full() || ui.get_lyrics_open()
    }

    /// The line that is sung now, for the mini player. It wakes up once for each line.
    pub fn mini_line(self: &Rc<Self>) {
        self.timers.mini.stop();
        let compact = self.compact.borrow();
        let Some(compact) = &*compact else { return };
        let position = self.snapshot.borrow().position;
        let state = self.lyrics.borrow();
        let now = written(position.now(), state.shift);
        let lines = state.lyrics.as_ref().filter(|lyrics| lyrics.timing != Timing::None).map_or(&[][..], |l| &l.lines);
        let after = lines.partition_point(|line| line.start <= now);
        let line = after.checked_sub(1).map(|at| &lines[at]).filter(|line| now < line.end + Duration::from_secs(4));
        compact.global::<Ui>().set_mini_line(line.map(|line| line.text.trim().into()).unwrap_or_default());
        let speed = position.speed.max(0.1);
        if let Some(next) = lines.get(after).filter(|_| position.running) {
            let again = self.on(|app, ()| app.mini_line());
            let wait = (next.start - now).div_f32(speed) + Duration::from_millis(10);
            self.timers.mini.start(TimerMode::SingleShot, wait, move || again(()));
        }
    }

    /// Brings the lyrics to the audible position and sets the time for the next look.
    pub fn lyrics_tick(self: &Rc<Self>) {
        self.timers.lyrics.stop();
        self.mini_line();
        let ui = self.ui();
        if !self.lyrics_shown() {
            return;
        }
        let position: PositionRef = self.snapshot.borrow().position;
        let now = written(position.now(), self.lyrics.borrow().shift);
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
            Some(next) => next.saturating_sub(now).div_f32(position.speed) + Duration::from_millis(1),
            None => return,
        };
        let again = self.on(|app, ()| app.lyrics_tick());
        self.timers.lyrics.start(TimerMode::SingleShot, wait, move || again(()));
    }

    /// Starts or ends the clock, whichever fits what is on the screen now.
    pub fn keep_time(self: &Rc<Self>) {
        self.timers.clock.stop();
        // Whole lines change with a timer; only words need every picture.
        let moving =
            self.lyrics_shown() && self.snapshot.borrow().position.running && self.ui().get_lyric_timing() == 3;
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
                self.timers.clock.start(TimerMode::SingleShot, Duration::from_secs(1), move || again(()));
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
            *self.clock.borrow_mut() = Clock::start(window, rate, || crate::app::post(|app| app.picture()));
        }
        self.lyrics_tick();
    }

    /// One beat of the clock. Words and progress move together, so they share one drawing.
    fn picture(self: &Rc<Self>) {
        let look = self.lyrics.borrow_mut().look.now();
        if look {
            self.keep_time();
        }
        match &*self.clock.borrow() {
            Some(clock) => clock.begun(),
            None => return,
        }
        if self.progress_due.take() {
            self.set_progress();
        }
        if self.lyrics.borrow().due.part.is_some() {
            self.lyrics_tick();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shift_moves_the_lyrics_and_a_jump_moves_back() {
        let at = Duration::from_millis;
        assert_eq!(written(at(5000), 400), at(4600));
        assert_eq!(written(at(5000), -400), at(5400));
        assert_eq!(written(at(100), 400), at(0));
        assert_eq!(written(written(at(5000), 400), -400), at(5000));
        assert_eq!([0, 200, -1400].map(shift_text), ["On time", "+0.2 s", "−1.4 s"]);
    }
}
