//! The control thread: carries out commands, joins decks and fills the ring.
//!
//! It never waits for a source or a decoder. Its only waits are timed sleeps that every command,
//! every deck and every lost device ends early.

use std::collections::VecDeque;
use std::sync::atomic::Ordering::*;
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use rtrb::{Producer, RingBuffer};

use crate::deck::{Deck, DeckState, Pull};
use crate::engine::{Config, Event, State, Track, Warning};
use crate::output::{OutputBackend, OutputStream};
use crate::render::{Buffering, Cut, Renderer, STEREO, Shared};
use crate::resample::{Converter, period, position};

/// The buffer is topped up this often: four times before 250 ms have passed.
const REFILL: Duration = Duration::from_millis(60);
/// Pause for looking again when something is expected very soon.
const SOON: Duration = Duration::from_millis(5);
/// After this silence the device is paused, so that Windows can sleep.
const QUIET: Duration = Duration::from_secs(3);
/// Room for the useful audio and for two generations of obsolete audio before it.
const RING_FACTOR: usize = 3;
const REOPEN: Duration = Duration::from_millis(500);
/// A cut must reach the renderer before the frame it is about: two Windows periods of 10 ms.
const CUT_LEAD: f32 = 0.020;
/// If the next song is still not ready when only this much is left, the converter is emptied. It
/// must be written before the ring runs dry: two device periods and one `SOON`, with some reserve.
const LAST_CALL: f32 = 0.040;

pub enum Command {
    Load(Track, Duration),
    SetNext(Option<Track>),
    Play,
    Pause,
    Seek(Duration),
    Stop,
    Sync(Sender<()>),
    OutputLost(u32),
    Quit,
}

/// Which song belongs to which part of the ring.
#[derive(Default)]
pub struct Timeline {
    pub rate: u32,
    segments: VecDeque<Segment>,
}

#[derive(Clone, Copy)]
struct Segment {
    /// First ring frame.
    index: u64,
    ticket: u64,
    /// Position in the song at `index`, in seconds.
    song_at: f64,
    /// Not reported as [`Event::Started`] yet.
    news: bool,
}

impl Timeline {
    pub fn at(&self, frame: u64) -> (Option<u64>, Duration) {
        let found = self.segments.iter().rev().find(|s| s.index <= frame);
        let Some(s) = found.or(self.segments.front()) else { return (None, Duration::ZERO) };
        let passed = frame.saturating_sub(s.index) as f64 / f64::from(self.rate.max(1));
        (Some(s.ticket), Duration::from_secs_f64(s.song_at + passed))
    }
}

/// Turns frames of the current song into frames of the ring.
struct Pipeline {
    from: u32,
    to: u32,
    converter: Option<Converter>,
    /// Ring frame that stands for input frame 0.
    base: u64,
    fed: u64,
    /// The newest input, kept so that a join can be undone. Only with a converter.
    recent: VecDeque<f32>,
}

impl Pipeline {
    fn new(from: u32, to: u32, base: u64) -> Option<Self> {
        let converter = if from == to { None } else { Some(Converter::new(from, to)?) };
        Some(Self { from, to, converter, base, fed: 0, recent: VecDeque::new() })
    }

    fn index_of(&self, frame: u64) -> u64 {
        self.base + position(frame, self.from, self.to)
    }

    fn push(&mut self, block: &[f32], out: &mut Vec<f32>) {
        self.fed += (block.len() / STEREO) as u64;
        match &mut self.converter {
            None => out.extend_from_slice(block),
            Some(c) => {
                c.push(block, out);
                self.recent.extend(block);
                // Half a second always covers the ring and the filter.
                let keep = self.from as usize / 2 * STEREO;
                let surplus = self.recent.len().saturating_sub(keep);
                self.recent.drain(..surplus);
            }
        }
    }

    fn finish(self, out: &mut Vec<f32>) {
        if let Some(c) = self.converter {
            c.finish(out);
        }
    }
}

/// A deck and what the control thread knows about its place in the ring.
struct Slot {
    deck: Deck,
    /// The next samples begin a new segment. `Some(true)` at the start of a song.
    opens_segment: Option<bool>,
    /// Pipeline frame where this song began, and where it ended.
    began: u64,
    ended: Option<u64>,
    /// Ring frame of the first sample.
    index: u64,
    ready_told: bool,
    failure_told: bool,
    damage_told: bool,
}

impl Slot {
    fn new(deck: Deck, is_start: bool) -> Self {
        Self {
            deck,
            opens_segment: Some(is_start),
            began: 0,
            ended: None,
            index: 0,
            ready_told: false,
            failure_told: false,
            damage_told: false,
        }
    }

    fn rewind(&mut self, frame: u64, is_start: bool) {
        self.deck.seek(frame);
        self.opens_segment = Some(is_start);
        self.ended = None;
    }
}

struct Output {
    stream: Box<dyn OutputStream>,
    ring: Producer<f32>,
    cuts: Producer<Cut>,
    /// Cuts that the renderer has not passed yet.
    open_cuts: Vec<Cut>,
    /// Useful frames to keep in the ring.
    depth: u64,
    rate: u32,
    asleep: bool,
}

pub struct Control {
    backend: Box<dyn OutputBackend>,
    config: Config,
    shared: Arc<Shared>,
    timeline: Arc<Mutex<Timeline>>,
    commands: Sender<Command>,
    on_event: Box<dyn Fn(Event) + Send>,

    output: Option<Output>,
    stream_number: u32,
    reopen_at: Option<Instant>,

    /// Still audible, while `current` is already being written behind it.
    outgoing: Option<Slot>,
    current: Option<Slot>,
    next: Option<Slot>,
    pipeline: Option<Pipeline>,
    /// Converted audio that did not fit into the ring yet.
    staged: Vec<f32>,
    /// Ring frames written so far, not counting `staged`.
    written: u64,
    state: State,
    quiet_since: Instant,
}

impl Control {
    pub fn new(
        backend: Box<dyn OutputBackend>,
        config: Config,
        shared: Arc<Shared>,
        timeline: Arc<Mutex<Timeline>>,
        commands: Sender<Command>,
        on_event: Box<dyn Fn(Event) + Send>,
    ) -> Self {
        Self {
            backend,
            config,
            shared,
            timeline,
            commands,
            on_event,
            output: None,
            stream_number: 0,
            reopen_at: None,
            outgoing: None,
            current: None,
            next: None,
            pipeline: None,
            staged: Vec::new(),
            written: 0,
            state: State::Idle,
            quiet_since: Instant::now(),
        }
    }

    pub fn run(mut self, inbox: &Receiver<Command>) {
        let _ = self.shared.control.set(thread::current());
        loop {
            loop {
                match inbox.try_recv() {
                    Ok(Command::Quit) | Err(TryRecvError::Disconnected) => return,
                    Ok(command) => self.obey(command),
                    Err(TryRecvError::Empty) => break,
                }
            }
            self.tick();
            match self.nap() {
                Some(time) => thread::park_timeout(time),
                None => thread::park(),
            }
        }
    }

    fn tick(&mut self) {
        self.reopen_if_due();
        self.fill();
        self.watch_decks();
        self.announce();
        self.update_state();
    }

    fn tell(&self, event: Event) {
        (self.on_event)(event);
    }

    fn with_timeline<R>(&self, f: impl FnOnce(&mut Timeline) -> R) -> R {
        f(&mut self.timeline.lock().unwrap_or_else(PoisonError::into_inner))
    }

    // ---- Commands ----------------------------------------------------------------------------

    fn obey(&mut self, command: Command) {
        match command {
            Command::Load(track, from) => self.load(track, from),
            Command::SetNext(track) => self.set_next(track),
            Command::Play => {
                self.shared.playing.store(true, Release);
                self.wake_output();
            }
            Command::Pause => self.shared.playing.store(false, Release),
            Command::Seek(to) => self.seek(to),
            Command::Stop => {
                self.forget_everything();
                self.current = None;
                self.next = None;
                self.shared.finish.store(self.written, Release);
            }
            Command::OutputLost(number) if number == self.stream_number => self.lose_output(),
            Command::Sync(done) => {
                self.tick();
                let _ = done.send(());
            }
            Command::OutputLost(_) | Command::Quit => {}
        }
    }

    fn open_deck(&self, track: Track, from: Duration) -> Deck {
        Deck::open(track, from, self.config.patience, thread::current())
    }

    fn load(&mut self, track: Track, from: Duration) {
        // A joined song that nobody has heard yet counts as prepared.
        let prepared = if self.outgoing.take().is_some() { self.current.take() } else { None };
        let prepared = prepared.or(self.next.take());
        self.forget_everything();
        self.current = Some(match prepared {
            Some(mut slot) if slot.deck.track.ticket == track.ticket => {
                let frame = slot.deck.info().map(|i| to_frame(from, i.rate));
                match frame {
                    // Nothing was taken from the deck yet: it can start as it is.
                    Some(0) if slot.opens_segment.is_some() => slot,
                    Some(frame) => {
                        slot.rewind(frame, true);
                        slot
                    }
                    None if from.is_zero() => slot,
                    None => Slot::new(self.open_deck(track, from), true),
                }
            }
            _ => Slot::new(self.open_deck(track, from), true),
        });
        self.shared.finish.store(u64::MAX, Release);
        self.ensure_output();
        self.wake_output();
    }

    /// Everything that is written becomes obsolete now.
    fn forget_everything(&mut self) {
        self.outgoing = None;
        self.pipeline = None;
        self.staged.clear();
        self.shared.jump_to.store(self.written, Release);
        if let Some(o) = &mut self.output {
            o.open_cuts.clear();
        }
        self.with_timeline(|t| t.segments.clear());
    }

    fn set_next(&mut self, track: Option<Track>) {
        let wanted = track.as_ref().map(|t| t.ticket);
        if self.outgoing.is_some() {
            let waiting = self.current.as_ref().map(|s| s.deck.track.ticket);
            if waiting == wanted {
                return;
            }
            if self.unjoin().is_none() {
                // Its first samples are leaving the buffer right now. Fade over to the right song.
                match track {
                    Some(track) => self.load(track, Duration::ZERO),
                    None => self.obey(Command::Stop),
                }
                return;
            }
        }
        if self.next.as_ref().map(|s| s.deck.track.ticket) != wanted {
            self.next = track.map(|t| Slot::new(self.open_deck(t, Duration::ZERO), true));
        }
        // After the end of the last song a new next song is only prepared, not started.
        if self.next.is_some() && self.current.is_some() {
            self.shared.finish.store(u64::MAX, Release);
        }
    }

    fn seek(&mut self, to: Duration) {
        if let Some(mut heard) = self.outgoing.take() {
            // The song that is audible is not the one being written. Go back to it.
            if let Some(mut waiting) = self.current.take() {
                waiting.rewind(0, true);
                self.next = Some(waiting);
            }
            heard.failure_told = false;
            self.current = Some(heard);
        }
        let Some(ticket) = self.current.as_ref().map(|s| s.deck.track.ticket) else { return };
        let untold = self.with_timeline(|t| t.segments.iter().any(|s| s.news && s.ticket == ticket));
        let Some(slot) = &mut self.current else { return };
        let is_start = untold || slot.opens_segment == Some(true);
        let Some(info) = slot.deck.info() else {
            // Not open yet: start it again at the wanted place.
            let track = slot.deck.track.clone();
            let deck = Deck::open(track, to, self.config.patience, thread::current());
            *slot = Slot::new(deck, true);
            return;
        };
        let end = info.frames.unwrap_or(u64::MAX);
        slot.rewind(to_frame(to, info.rate).min(end), is_start);
        let place = slot.deck.next_frame() as f64 / f64::from(info.rate);
        self.forget_everything();
        self.shared.finish.store(u64::MAX, Release);
        // The clock shows the new place at once.
        let index = self.written;
        self.with_timeline(|t| {
            t.segments.push_back(Segment { index, ticket, song_at: place, news: is_start });
        });
        self.wake_output();
        self.tell(Event::Moved { ticket });
    }

    // ---- Filling the ring --------------------------------------------------------------------

    /// Frames that may be written now. The ring is larger than its useful content, because audio
    /// that a seek or a new next song made obsolete stays inside until the renderer passes it.
    fn space(&self) -> usize {
        self.output.as_ref().map_or(0, |o| {
            (o.ring.slots() / STEREO).min(o.depth.saturating_sub(self.unread()) as usize)
        })
    }

    /// Moves staged audio into the ring. True when nothing is left over.
    fn flush(&mut self) -> bool {
        let space = self.space();
        let Some(output) = &mut self.output else { return false };
        let n = self.staged.len().min(space * STEREO);
        if n > 0 && output.ring.push_entire_slice(&self.staged[..n]).is_ok() {
            self.staged.drain(..n);
            self.written += (n / STEREO) as u64;
        }
        self.staged.is_empty()
    }

    fn produced(&self) -> u64 {
        self.written + (self.staged.len() / STEREO) as u64
    }

    /// Useful frames in the ring.
    fn unread(&self) -> u64 {
        let start = self.shared.read.load(Acquire).max(self.shared.jump_to.load(Acquire));
        let cuts = self.output.iter().flat_map(|o| &o.open_cuts);
        let obsolete: u64 = cuts.map(|c| c.to.saturating_sub(c.from.max(start))).sum();
        self.written.saturating_sub(start).saturating_sub(obsolete)
    }

    fn rate(&self) -> u32 {
        self.output.as_ref().map_or(48_000, |o| o.rate)
    }

    fn fill(&mut self) {
        while self.output.is_some() && self.flush() && self.space() > 0 {
            let Some(slot) = &mut self.current else { return };
            if !slot.deck.is_ready() && slot.opens_segment.is_some() {
                if matches!(slot.deck.state(), DeckState::Failed(_)) && !self.join_next() {
                    return;
                }
                if self.current.as_ref().is_some_and(|s| !s.deck.is_ready()) {
                    return;
                }
                continue;
            }
            if slot.opens_segment.is_some() && !self.begin_segment() {
                return;
            }
            let Some(slot) = &mut self.current else { return };
            match slot.deck.pull() {
                Pull::Audio(block) => {
                    if let Some(p) = &mut self.pipeline {
                        p.push(&block, &mut self.staged);
                    }
                }
                Pull::Wait => return,
                Pull::End => {
                    if slot.ended.is_none() {
                        slot.ended = Some(self.pipeline.as_ref().map_or(0, |p| p.fed));
                    }
                    if !self.join_next() {
                        return;
                    }
                }
            }
        }
    }

    /// Connects the current deck to the pipeline and notes where its audio starts.
    fn begin_segment(&mut self) -> bool {
        let to = self.rate();
        let Some(slot) = &mut self.current else { return false };
        let Some(info) = slot.deck.info() else { return false };
        if self.pipeline.as_ref().is_some_and(|p| p.from != info.rate || p.to != to) {
            if let Some(p) = self.pipeline.take() {
                p.finish(&mut self.staged);
            }
        }
        if self.pipeline.is_none() {
            let base = self.written + (self.staged.len() / STEREO) as u64;
            self.pipeline = Pipeline::new(info.rate, to, base);
        }
        let Some(p) = &self.pipeline else { return false };
        slot.began = p.fed;
        slot.index = p.index_of(p.fed);
        let mut segment = Segment {
            index: slot.index,
            ticket: slot.deck.track.ticket,
            song_at: slot.deck.next_frame() as f64 / f64::from(info.rate),
            news: slot.opens_segment == Some(true),
        };
        slot.opens_segment = None;
        // Only a song that begins behind silence needs the mark; joined songs are never faded.
        if segment.song_at == 0.0 && self.unread() == 0 {
            self.shared.song_start.store(segment.index, Release);
        }
        self.with_timeline(|t| {
            t.rate = to;
            // A seek has already left a provisional mark for the same place. Its news may be told.
            if let Some(mark) = t.segments.iter().find(|s| s.index == segment.index) {
                segment.news = mark.news;
            }
            t.segments.retain(|s| s.index != segment.index);
            t.segments.push_back(segment);
        });
        true
    }

    /// The current deck has no more audio. True if another one took over.
    fn join_next(&mut self) -> bool {
        match &self.next {
            Some(next) if next.deck.is_ready() => {
                self.report_end();
                self.watch_next();
                let old = std::mem::replace(&mut self.current, self.next.take());
                // A song that never became audible needs no way back.
                self.outgoing = old.filter(|s| s.ended.is_some());
                true
            }
            _ => {
                let low = (self.rate() as f32 * LAST_CALL) as u64;
                if self.next.is_none() || self.unread() < low {
                    if let Some(p) = self.pipeline.take() {
                        p.finish(&mut self.staged);
                    }
                    if self.flush() && self.next.is_none() {
                        self.shared.finish.store(self.written, Release);
                    }
                }
                false
            }
        }
    }

    /// Takes back the join to the current song while the previous one is still audible, and returns
    /// the song that was taken back. `None` if it is too late.
    fn unjoin(&mut self) -> Option<Slot> {
        let joined = self.current.as_ref()?;
        let heard = self.outgoing.as_ref()?;
        if joined.opens_segment.is_some() {
            // Joined, but nothing of it was written.
            let taken = self.current.take();
            self.current = self.outgoing.take();
            return taken;
        }
        let (border, began) = (joined.index, joined.began);
        let lead = (self.rate() as f32 * CUT_LEAD) as u64;
        let earliest = self.shared.read.load(Acquire) + lead;
        let info = heard.deck.info()?;
        let length = heard.deck.next_frame();
        let ticket = heard.deck.track.ticket;
        // With a converter, the last samples before the border already contain the wrong song. So
        // the end of the old song is converted again, from a place where both rates meet.
        let redo = self.pipeline.as_ref().filter(|p| p.converter.is_some() && began > 0).and_then(|p| {
            let reach = p.converter.as_ref()?.reach();
            let q = period(p.from, p.to);
            let cut = began.saturating_sub(reach) / q * q;
            let warm = reach.next_multiple_of(q).min(cut);
            let held = (p.recent.len() / STEREO) as u64;
            let first = p.fed - held;
            let from = cut.checked_sub(warm).filter(|&f| f >= first)?;
            let range = (from - first) as usize * STEREO..(began - first) as usize * STEREO;
            let tail: Vec<f32> = p.recent.range(range).copied().collect();
            Some((p.index_of(cut), warm, tail, began - cut))
        });
        let cut_at = redo.as_ref().map_or(border, |r| r.0);
        if cut_at < earliest {
            return None;
        }
        if cut_at >= self.written {
            self.staged.truncate((cut_at - self.written) as usize * STEREO);
        } else {
            self.staged.clear();
            let cut = Cut { from: cut_at, to: self.written };
            let read = self.shared.read.load(Acquire);
            let output = self.output.as_mut()?;
            if output.cuts.push(cut).is_err() {
                return None;
            }
            output.open_cuts.retain(|c| c.to > read && c.from < cut.from);
            output.open_cuts.push(cut);
        }
        self.pipeline = None;
        self.with_timeline(|t| t.segments.retain(|s| s.index < border));
        if let Some((_, warm, tail, left)) = redo {
            let base = self.produced();
            let mut p = Pipeline::new(info.rate, self.rate(), base)?;
            if let Some(c) = &mut p.converter {
                c.warm_up(warm);
                c.push(&tail, &mut self.staged);
            }
            p.fed = left;
            p.recent.extend(&tail);
            let song_at = (length - left) as f64 / f64::from(info.rate);
            self.pipeline = Some(p);
            self.with_timeline(|t| {
                t.segments.push_back(Segment { index: base, ticket, song_at, news: false });
            });
        }
        let taken = self.current.take();
        self.current = self.outgoing.take();
        taken
    }

    // ---- Watching ----------------------------------------------------------------------------

    /// Reports how the current song ended.
    fn report_end(&mut self) {
        let Some(slot) = &mut self.current else { return };
        if slot.failure_told {
            return;
        }
        slot.failure_told = true;
        let ticket = slot.deck.track.ticket;
        let event = match (slot.deck.state(), slot.deck.info()) {
            (DeckState::Failed(reason), _) => Event::Failed { ticket, reason },
            (_, Some(info)) => {
                let missing = info.frames.unwrap_or(0).saturating_sub(slot.deck.next_frame());
                // Lengths in some files are estimates; only a clear loss is worth a message.
                if missing <= u64::from(info.rate) / 2 {
                    return;
                }
                Event::Warning { ticket, warning: Warning::CutOff }
            }
            _ => return,
        };
        self.tell(event);
    }

    fn watch_decks(&mut self) {
        if let Some(slot) = &mut self.current {
            if !slot.damage_told && slot.deck.bad_packets() > 0 {
                slot.damage_told = true;
                let ticket = slot.deck.track.ticket;
                self.tell(Event::Warning { ticket, warning: Warning::Damaged });
            }
        }
        self.watch_next();
        let finished = self.shared.finish.load(Acquire);
        let done = finished != u64::MAX && self.shared.read.load(Acquire) >= finished;
        if done && self.current.is_some() && self.next.is_none() {
            // A very short song may have started since the last look as well.
            self.announce();
            self.report_end();
            self.current = None;
            self.outgoing = None;
            self.pipeline = None;
            self.with_timeline(|t| t.segments.clear());
            self.tell(Event::Ended);
        }
    }

    fn watch_next(&mut self) {
        if let Some(slot) = &mut self.next {
            let ticket = slot.deck.track.ticket;
            if let DeckState::Failed(reason) = slot.deck.state() {
                self.next = None;
                self.tell(Event::Failed { ticket, reason });
            } else if !slot.ready_told && slot.deck.is_ready() {
                slot.ready_told = true;
                self.tell(Event::Prepared { ticket });
            }
        }
    }

    /// Reports songs whose first sample has reached the device.
    fn announce(&mut self) {
        let read = self.shared.read.load(Acquire);
        let started: Vec<u64> = self.with_timeline(|t| {
            while t.segments.len() > 1 && t.segments[1].index <= read {
                if t.segments[0].news {
                    break;
                }
                t.segments.pop_front();
            }
            let new = t.segments.iter_mut().filter(|s| s.news && s.index <= read);
            new.map(|s| {
                s.news = false;
                s.ticket
            })
            .collect()
        });
        for ticket in started {
            if self.outgoing.as_ref().is_some_and(|s| s.deck.track.ticket != ticket) {
                self.outgoing = None;
            }
            let slots = [&self.current, &self.outgoing];
            let slot = slots.into_iter().flatten().find(|s| s.deck.track.ticket == ticket);
            let Some(info) = slot.and_then(|s| s.deck.info()) else { continue };
            let length = info.frames.map(|n| Duration::from_secs_f64(n as f64 / f64::from(info.rate)));
            self.tell(Event::Started { ticket, length, codec: info.codec, rate: info.rate });
        }
    }

    fn update_state(&mut self) {
        let playing = self.shared.playing.load(Acquire);
        let state = match (&self.current, playing) {
            (None, _) => State::Idle,
            (_, false) => State::Paused,
            _ if self.output.is_none() || self.shared.holding.load(Acquire) => State::Buffering,
            _ => State::Playing,
        };
        if state != self.state {
            self.state = state;
            self.tell(Event::State(state));
        }
        if matches!(state, State::Idle | State::Paused) {
            if self.quiet_since.elapsed() >= QUIET
                && let Some(o) = &mut self.output
                && !o.asleep
            {
                o.asleep = true;
                o.stream.pause();
            }
        } else {
            self.quiet_since = Instant::now();
        }
    }

    /// How long nothing can happen by itself. `None`: until somebody wakes this thread.
    fn nap(&self) -> Option<Duration> {
        if self.reopen_at.is_some() {
            return Some(REOPEN);
        }
        match self.state {
            State::Idle | State::Paused => match &self.output {
                Some(o) if !o.asleep => Some(QUIET.saturating_sub(self.quiet_since.elapsed()).max(SOON)),
                _ => None,
            },
            State::Buffering => Some(SOON),
            State::Playing if self.next.is_some() && self.current.as_ref().is_some_and(|s| s.ended.is_some()) => {
                Some(SOON)
            }
            State::Playing => {
                let read = self.shared.read.load(Acquire);
                let border = self.with_timeline(|t| t.segments.iter().find(|s| s.news).map(|s| s.index));
                let border = border.or(Some(self.shared.finish.load(Acquire)).filter(|&f| f != u64::MAX));
                let until = border.map_or(REFILL, |b| {
                    Duration::from_secs_f64(b.saturating_sub(read) as f64 / f64::from(self.rate()))
                });
                Some(until.clamp(SOON, REFILL))
            }
        }
    }

    // ---- Output ------------------------------------------------------------------------------

    fn ensure_output(&mut self) {
        if self.output.is_some() || self.reopen_at.is_some_and(|at| Instant::now() < at) {
            return;
        }
        self.stream_number += 1;
        let (number, commands, control) =
            (self.stream_number, self.commands.clone(), thread::current());
        let lost = Box::new(move || {
            let _ = commands.send(Command::OutputLost(number));
            control.unpark();
        });
        let (shared, config, start_at) = (&self.shared, &self.config, self.written);
        let mut parts = None;
        let mut make = |rate: u32| {
            let frames = |d: Duration| (d.as_secs_f32() * rate as f32) as usize;
            let (ring, ring_out) = RingBuffer::new(frames(config.ring) * RING_FACTOR * STEREO);
            let (cuts, cuts_out) = RingBuffer::new(16);
            parts = Some((ring, cuts, rate, frames(config.ring) as u64));
            let buffering = Buffering {
                start_frames: frames(config.start),
                rebuffer_frames: frames(config.rebuffer),
            };
            Renderer::new(ring_out, cuts_out, shared.clone(), rate, start_at, buffering)
        };
        let result = self.backend.open(&mut make, lost);
        match (result, parts) {
            (Ok(stream), Some((ring, cuts, rate, depth))) => {
                self.shared.read.store(self.written, Release);
                self.with_timeline(|t| t.rate = rate);
                self.output = Some(Output {
                    stream,
                    ring,
                    cuts,
                    open_cuts: Vec::new(),
                    depth,
                    rate,
                    asleep: false,
                });
                if self.reopen_at.take().is_some() {
                    self.tell(Event::OutputBack { rate });
                }
            }
            (result, _) => {
                if self.reopen_at.is_none() {
                    let error = result.err().unwrap_or(crate::output::OutputError::Refused);
                    self.tell(Event::OutputLost(error));
                }
                self.reopen_at = Some(Instant::now() + REOPEN);
            }
        }
    }

    fn reopen_if_due(&mut self) {
        if self.reopen_at.is_some_and(|at| Instant::now() >= at) {
            self.ensure_output();
        }
    }

    fn wake_output(&mut self) {
        self.quiet_since = Instant::now();
        if let Some(o) = &mut self.output
            && o.asleep
        {
            o.asleep = false;
            o.stream.play();
        }
    }

    /// The device is gone, and with it everything in the ring. Continues at the last audible place
    /// as soon as there is a device again.
    fn lose_output(&mut self) {
        let audible = self.shared.audible(self.rate());
        let (_, place) = self.with_timeline(|t| t.at(audible));
        self.output = None;
        self.shared.holding.store(true, Release);
        self.reopen_at = Some(Instant::now());
        self.tell(Event::OutputLost(crate::output::OutputError::NoDevice));
        if self.current.as_ref().is_some_and(|s| s.opens_segment.is_none()) || self.outgoing.is_some() {
            self.seek(place);
        }
        // Nothing of the old ring will ever be read.
        self.staged.clear();
        self.shared.jump_to.store(self.written, Release);
    }
}

fn to_frame(at: Duration, rate: u32) -> u64 {
    (at.as_nanos() * u128::from(rate) + 500_000_000).div_euclid(1_000_000_000) as u64
}

