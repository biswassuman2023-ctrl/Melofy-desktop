//! The playback session: carries out the commands of the clients, follows the engine and publishes
//! snapshots.
//!
//! One thread owns the queue and all state. Commands and engine events arrive in one channel, so
//! there is one order of events and no lock around decisions. Every song handed to the engine gets
//! a new ticket; an event with a ticket that is no longer wanted cannot change anything.

use std::collections::VecDeque;
use std::io;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use melofy_api::*;
use melofy_engine::{Config, Engine, Event, OpenSource, OutputBackend, Reason, State, Track, Warning};

use crate::queue::Queue;

/// "Previous" restarts the song after this time.
const RESTART_AFTER: Duration = Duration::from_secs(3);
/// While a song starts, the clock is asked until it runs.
const SOON: Duration = Duration::from_millis(10);
/// The sound card and the system have separate clocks. Even a poor pair (0.1 %) drifts by only
/// 5 ms in this time.
const REANCHOR: Duration = Duration::from_secs(5);
/// Below this, a correction of the position is not worth a new snapshot.
const DRIFT: Duration = Duration::from_millis(15);
/// Tickets of songs that may still be named by an event under way.
const REMEMBERED: usize = 32;
const START_VOLUME: f32 = 0.8;

/// Finds the audio of a song. `None` for entries without audio.
pub type Resolve = dyn Fn(SongId) -> Option<Arc<OpenSource>> + Send + Sync;

enum Message {
    Command(Command),
    Event(Event),
    /// The library has changed.
    Library,
    Quit,
}

/// A list that was still being read when it began to play.
struct Growing {
    list: PlaylistId,
    /// Songs that are in the queue already. Zero: playing waits for the first ones.
    known: usize,
    from: Option<usize>,
    /// The song that a radio began with, before the radio itself was there.
    radio: Option<SongId>,
}

struct Published {
    player: RwLock<Arc<PlayerSnapshot>>,
    queue: RwLock<Arc<QueueSnapshot>>,
    listeners: Mutex<Vec<Box<dyn Fn() + Send + Sync>>>,
}

pub struct Session {
    inbox: Sender<Message>,
    published: Arc<Published>,
    thread: Option<JoinHandle<()>>,
}

impl Session {
    /// Plays the files that the library names.
    pub fn new(library: Arc<dyn Library>, output: Box<dyn OutputBackend>) -> io::Result<Self> {
        let files = library.clone();
        let resolve = move |song| {
            let path = files.file(song)?;
            Some(Track::file(0, path).open)
        };
        Self::with(library, Arc::new(resolve), output, Config::default(), START_VOLUME)
    }

    pub fn with(
        library: Arc<dyn Library>,
        resolve: Arc<Resolve>,
        output: Box<dyn OutputBackend>,
        config: Config,
        volume: f32,
    ) -> io::Result<Self> {
        let (inbox, messages) = channel();
        let published = Arc::new(Published {
            player: RwLock::new(Arc::new(PlayerSnapshot {
                version: 0,
                state: PlayState::Idle,
                song: None,
                position: PositionRef { position: Duration::ZERO, at: Instant::now(), running: false },
                volume,
                shuffle: false,
                repeat: Repeat::Off,
                notice: None,
            })),
            queue: RwLock::default(),
            listeners: Mutex::default(),
        });
        let events = inbox.clone();
        let engine = Engine::new(output, config, move |event| {
            let _ = events.send(Message::Event(event));
        })?;
        engine.set_volume(gain(volume));
        let news = inbox.clone();
        library.on_change(Box::new(move || {
            let _ = news.send(Message::Library);
        }));
        let seed = SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
        let worker = Worker {
            engine,
            library,
            resolve,
            published: published.clone(),
            queue: Queue::new(seed),
            tickets: VecDeque::new(),
            last_ticket: 0,
            loaded: None,
            next: None,
            growing: None,
            length: None,
            stopped: 0,
            state: State::Idle,
            wants_play: false,
            volume,
            notice: None,
            notices: 0,
            version: 0,
            queue_version: 0,
        };
        let thread = std::thread::Builder::new().name("melofy-session".into()).spawn(move || worker.run(&messages))?;
        Ok(Self { inbox, published, thread: Some(thread) })
    }
}

impl Player for Session {
    fn send(&self, command: Command) {
        let _ = self.inbox.send(Message::Command(command));
    }

    fn player(&self) -> Arc<PlayerSnapshot> {
        self.published.player.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn queue(&self) -> Arc<QueueSnapshot> {
        self.published.queue.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn on_change(&self, notify: Box<dyn Fn() + Send + Sync>) {
        self.published.listeners.lock().unwrap_or_else(PoisonError::into_inner).push(notify);
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.inbox.send(Message::Quit);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// The slider is linear in loudness: ten decibels are twice as loud (the sone scale), so half the
/// way must be 10 dB below the top. 0.5 ^ 1.661 is that factor.
pub fn gain(volume: f32) -> f32 {
    volume.clamp(0.0, 1.0).powf(1.661)
}

fn problem(reason: Reason) -> Problem {
    match reason {
        Reason::NotFound => Problem::NotFound,
        Reason::AccessDenied => Problem::NoAccess,
        Reason::SourceLost => Problem::Offline,
        Reason::Unsupported => Problem::Unsupported,
        Reason::Empty | Reason::NotAudio | Reason::Damaged | Reason::Internal => Problem::Damaged,
    }
}

struct Worker {
    engine: Engine,
    library: Arc<dyn Library>,
    resolve: Arc<Resolve>,
    published: Arc<Published>,
    queue: Queue,
    /// Which queue entry a ticket stands for, newest last.
    tickets: VecDeque<(u64, EntryId)>,
    last_ticket: u64,
    /// What the engine plays, and what it has prepared.
    loaded: Option<(u64, EntryId)>,
    next: Option<(u64, EntryId)>,
    growing: Option<Growing>,
    /// What the files of songs say about their length, for songs without a stated one.
    length: Option<(u64, Duration)>,
    /// The last ticket before playback was stopped. Older ones cannot start any more.
    stopped: u64,
    state: State,
    wants_play: bool,
    volume: f32,
    notice: Option<Notice>,
    notices: u64,
    version: u64,
    queue_version: u64,
}

impl Worker {
    fn run(mut self, messages: &Receiver<Message>) {
        loop {
            let message = match self.patience() {
                None => messages.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(time) => messages.recv_timeout(time),
            };
            match message {
                Ok(Message::Command(c)) => self.obey(c),
                Ok(Message::Event(e)) => self.follow(e),
                Ok(Message::Library) => self.grow(),
                Err(RecvTimeoutError::Timeout) => {}
                Ok(Message::Quit) | Err(RecvTimeoutError::Disconnected) => return,
            }
            self.publish();
        }
    }

    fn patience(&self) -> Option<Duration> {
        match self.state {
            State::Playing if self.engine.clock().running => Some(REANCHOR),
            State::Playing => Some(SOON),
            _ => None,
        }
    }

    // ---- Commands ----------------------------------------------------------------------------

    fn obey(&mut self, command: Command) {
        match command {
            Command::PlayAlbum { album, from } => {
                let songs = self.library.album_songs(album);
                let start = from.and_then(|s| songs.iter().position(|&x| x == s));
                self.start_list(&songs, Origin::Album(album), start);
            }
            Command::PlayPlaylist { playlist, from } => self.play_playlist(playlist, from),
            Command::PlayRadio(song) => self.play_radio(song),
            Command::PlaySong(song) => self.start_list(&[song], Origin::User, Some(0)),
            Command::PlaySongs(songs) => self.start_list(&songs, Origin::User, None),
            Command::QueueSongs { songs, next } => {
                self.queue.insert_all(&songs, next);
                self.plan_next();
            }
            Command::PlayNext(song) | Command::AddToQueue(song) => {
                if matches!(command, Command::PlayNext(_)) {
                    self.queue.play_next(song);
                } else {
                    self.queue.add(song);
                }
                self.plan_next();
            }
            Command::RemoveFromQueue(id) => {
                self.queue.remove(id);
                self.plan_next();
            }
            Command::ClearUpcoming => {
                self.growing = None;
                self.queue.clear_upcoming();
                self.plan_next();
            }
            Command::UndoQueue => {
                self.queue.undo();
                self.plan_next();
            }
            Command::JumpTo(id) => {
                self.queue.go_to(id);
                self.play_current(true);
            }
            Command::TogglePlay if self.wants_play && self.loaded.is_some() => self.pause(),
            Command::TogglePlay | Command::Play => self.play(),
            Command::Pause => self.pause(),
            Command::Next => match self.queue.skip_target() {
                Some(e) => {
                    self.queue.go_to(e.id);
                    self.play_current(self.wants_play);
                }
                None => self.stop(),
            },
            Command::Previous => {
                let played = self.engine.clock().position;
                match self.queue.before().filter(|_| played < RESTART_AFTER || self.loaded.is_none()) {
                    Some(e) => {
                        self.queue.go_to(e.id);
                        self.play_current(self.wants_play);
                    }
                    None => self.engine.seek(Duration::ZERO),
                }
            }
            Command::SeekTo(to) => self.engine.seek(to),
            Command::SeekBy(seconds) => {
                let now = self.engine.clock().position;
                let by = Duration::from_secs(u64::from(seconds.unsigned_abs()));
                self.engine.seek(if seconds < 0 { now.saturating_sub(by) } else { now + by });
            }
            Command::SetVolume(v) => {
                self.volume = if v.is_finite() { v.clamp(0.0, 1.0) } else { self.volume };
                self.engine.set_volume(gain(self.volume));
            }
            Command::SetShuffle(on) => {
                self.queue.set_shuffle(on);
                self.plan_next();
            }
            Command::SetRepeat(repeat) => {
                self.queue.set_repeat(repeat);
                self.plan_next();
            }
        }
    }

    fn state_of(&self, list: PlaylistId) -> ListState {
        self.library.online().filter(|_| list.is_online()).map_or(ListState::Ready, |online| online.state(list))
    }

    fn play_playlist(&mut self, list: PlaylistId, from: Option<usize>) {
        let songs = self.library.playlist_songs(list);
        self.start_list(&songs, Origin::Playlist(list), from);
        self.growing = Some(Growing { list, known: songs.len(), from, radio: None });
        self.grow();
    }

    fn play_radio(&mut self, song: SongId) {
        let Some(list) = self.library.online().and_then(|online| online.radio(song)) else {
            return self.start_list(&[song], Origin::User, Some(0));
        };
        self.start_list(&[song], Origin::Playlist(list), Some(0));
        self.growing = Some(Growing { list, known: 1, from: None, radio: Some(song) });
        self.grow();
    }

    /// Takes over what has arrived of the list that plays.
    fn grow(&mut self) {
        let Some(mut growing) = self.growing.take() else { return };
        // Asked for first: what is there after "ready" is everything.
        let state = self.state_of(growing.list);
        let songs = self.library.playlist_songs(growing.list);
        if growing.known == 0 && !songs.is_empty() {
            self.start_list(&songs, Origin::Playlist(growing.list), growing.from);
        } else if !songs.is_empty() {
            if let Some(song) = growing.radio.take() {
                growing.known = usize::from(songs.first() == Some(&song));
            }
            if let Some(new) = songs.get(growing.known..).filter(|new| !new.is_empty()) {
                self.queue.extend(new, Origin::Playlist(growing.list));
                self.plan_next();
            }
        }
        growing.known = songs.len().max(growing.known);
        match state {
            ListState::Loading => self.growing = Some(growing),
            ListState::Failed(problem) if growing.known == 0 => self.report(problem, None),
            _ => {}
        }
        // The last song ended before the next one was known.
        if self.loaded.is_none() && self.wants_play {
            match self.queue.following() {
                Some(entry) => {
                    self.queue.go_to(entry.id);
                    self.play_current(true);
                }
                None => self.wants_play = self.growing.is_some(),
            }
        }
    }

    fn start_list(&mut self, songs: &[SongId], origin: Origin, start: Option<usize>) {
        if songs.is_empty() {
            return;
        }
        self.growing = None;
        self.queue.replace(songs, origin, start);
        // Without a chosen song, begin with the first one that has audio.
        if start.is_none() {
            let list = self.queue.current().into_iter().chain(self.queue.upcoming());
            let first = list.take(songs.len()).find(|e| self.has_audio(e.song));
            if let Some(e) = first {
                self.queue.go_to(e.id);
            }
        }
        self.play_current(true);
    }

    fn has_audio(&self, song: SongId) -> bool {
        self.library.song(song).is_some_and(|s| s.playable)
    }

    fn play(&mut self) {
        self.wants_play = true;
        if self.loaded.is_some() {
            self.engine.play();
        } else if self.queue.current().is_some() {
            self.play_current(true);
        } else if let Some(e) = self.queue.skip_target() {
            // Songs were added to an empty queue.
            self.queue.go_to(e.id);
            self.play_current(true);
        }
    }

    fn pause(&mut self) {
        self.wants_play = false;
        self.engine.pause();
    }

    fn stop(&mut self) {
        self.engine.stop();
        self.stopped = self.last_ticket;
        self.loaded = None;
        self.next = None;
        self.wants_play = false;
    }

    fn track(&mut self, entry: QueueEntry) -> Option<Track> {
        let open = (self.resolve)(entry.song)?;
        self.last_ticket += 1;
        self.tickets.push_back((self.last_ticket, entry.id));
        if self.tickets.len() > REMEMBERED {
            self.tickets.pop_front();
        }
        Some(Track { ticket: self.last_ticket, open })
    }

    /// Hands the current entry to the engine.
    fn play_current(&mut self, and_play: bool) {
        let Some(entry) = self.queue.current() else { return };
        let prepared = self.next.filter(|n| n.1 == entry.id);
        let track = match prepared {
            // The engine keeps its prepared song when it sees the same ticket again.
            Some((ticket, _)) => (self.resolve)(entry.song).map(|open| Track { ticket, open }),
            None => self.track(entry),
        };
        self.next = None;
        let Some(track) = track else {
            // An entry without audio is shown, but cannot play.
            self.stop();
            self.report(Problem::DemoOnly, Some(entry.song));
            return;
        };
        self.loaded = Some((track.ticket, entry.id));
        self.wants_play = and_play;
        if !and_play {
            self.engine.pause();
        }
        self.engine.load(track, Duration::ZERO);
        if and_play {
            self.engine.play();
        }
        self.plan_next();
    }

    /// Tells the engine what follows. Does nothing if that is still the same entry.
    fn plan_next(&mut self) {
        let Some(loaded) = self.loaded else { return };
        loop {
            let wanted = self.queue.following();
            let same = match (wanted, self.next) {
                // Repeating one song needs a new ticket each time it starts.
                (Some(w), Some(n)) => w.id == n.1 && n.0 != loaded.0,
                (None, None) => true,
                _ => false,
            };
            if same {
                return;
            }
            let Some(entry) = wanted else {
                self.next = None;
                self.engine.set_next(None);
                return;
            };
            match self.track(entry) {
                Some(track) => {
                    self.next = Some((track.ticket, entry.id));
                    self.engine.set_next(Some(track));
                    return;
                }
                // Songs without audio are passed over when nobody asked for them.
                None => self.queue.mark_broken(entry.id),
            }
        }
    }

    // ---- Events ------------------------------------------------------------------------------

    fn entry_of(&self, ticket: u64) -> Option<QueueEntry> {
        let id = self.tickets.iter().rev().find(|t| t.0 == ticket)?.1;
        self.queue.get(id)
    }

    fn follow(&mut self, event: Event) {
        match event {
            Event::Started { ticket, length, .. } => {
                if ticket <= self.stopped {
                    return;
                }
                self.length = length.filter(|length| !length.is_zero()).map(|length| (ticket, length));
                if self.loaded.is_some_and(|l| l.0 == ticket) {
                    return;
                }
                // Only the prepared song can follow by itself. If the queue was changed at the very
                // same moment, the song may be one that was prepared before; it is audible, so it
                // is the truth.
                if self.loaded.is_some_and(|l| l.0 > ticket) {
                    return;
                }
                let Some(entry) = self.entry_of(ticket) else { return };
                if self.next.is_some_and(|n| n.0 == ticket) {
                    self.next = None;
                }
                self.loaded = Some((ticket, entry.id));
                self.queue.go_to(entry.id);
                self.plan_next();
            }
            Event::Failed { ticket, reason } => {
                let Some(entry) = self.entry_of(ticket) else { return };
                let is_next = self.next.is_some_and(|n| n.0 == ticket);
                if !is_next && self.loaded.is_none_or(|l| l.0 != ticket) {
                    return;
                }
                let stated = self.library.online().and_then(|online| online.problem(entry.song));
                let problem = stated.unwrap_or_else(|| problem(reason));
                // Then the other songs of the service would fail as well. The queue stays as it is.
                if entry.song.is_online() && matches!(problem, Problem::Busy | Problem::Withheld | Problem::Offline) {
                    if is_next {
                        // Tried once more when its turn comes.
                        self.next = None;
                        self.engine.set_next(None);
                    } else {
                        self.stop();
                        self.report(problem, Some(entry.song));
                    }
                    return;
                }
                self.report(problem, Some(entry.song));
                self.queue.mark_broken(entry.id);
                if is_next {
                    self.next = None;
                }
                self.plan_next();
            }
            Event::Ended => {
                let played = self.loaded.take().is_some();
                self.wants_play = played && self.growing.is_some();
                // A song that was added in the last moment was prepared but not started, and an
                // online one may have been out of reach when it was to be prepared.
                let late = self.queue.following().filter(|e| played && e.song.is_online()).map(|e| e.id);
                if let Some(id) = self.next.map(|next| next.1).or(late) {
                    self.queue.go_to(id);
                    self.play_current(true);
                }
            }
            Event::State(state) => self.state = state,
            Event::Warning { ticket, warning } => {
                if let (Some(e), Warning::CutOff) = (self.entry_of(ticket), warning) {
                    self.report(Problem::CutOff, Some(e.song));
                }
            }
            Event::OutputLost(_) => self.report(Problem::OutputLost, None),
            Event::Prepared { .. } | Event::Moved { .. } | Event::OutputBack { .. } => {}
        }
    }

    fn report(&mut self, problem: Problem, song: Option<SongId>) {
        self.notices += 1;
        let song = song.and_then(|s| self.library.song(s)).map(|s| s.title);
        self.notice = Some(Notice { serial: self.notices, problem, song });
    }

    // ---- Snapshots ---------------------------------------------------------------------------

    fn publish(&mut self) {
        let queue_changed = self.publish_queue();
        let player_changed = self.publish_player();
        if queue_changed || player_changed {
            for notify in self.published.listeners.lock().unwrap_or_else(PoisonError::into_inner).iter() {
                notify();
            }
        }
    }

    fn publish_queue(&mut self) -> bool {
        let (current, upcoming) = (self.queue.current(), self.queue.upcoming());
        let mut slot = self.published.queue.write().unwrap_or_else(PoisonError::into_inner);
        if slot.current == current && *slot.upcoming == *upcoming {
            return false;
        }
        self.queue_version += 1;
        *slot = Arc::new(QueueSnapshot { version: self.queue_version, current, upcoming: upcoming.into() });
        true
    }

    fn publish_player(&mut self) -> bool {
        let old = self.published.player.read().unwrap_or_else(PoisonError::into_inner).clone();
        let clock = self.engine.clock();
        let ours = clock.ticket.is_some() && clock.ticket == self.loaded.map(|l| l.0);
        let position = PositionRef {
            // Between two songs, the clock may already or still belong to the other one.
            position: if ours { clock.position } else { Duration::ZERO },
            at: Instant::now(),
            running: ours && clock.running,
        };
        let state = match (self.loaded, self.wants_play, self.state) {
            // The last known song has ended, and more of the list is on its way.
            (None, true, _) if self.growing.is_some() => PlayState::Buffering,
            (None, ..) => PlayState::Idle,
            (_, false, _) => PlayState::Paused,
            (_, true, State::Playing) => PlayState::Playing,
            (_, true, _) => PlayState::Buffering,
        };
        let id = self.queue.current().map(|e| e.song);
        let measured = self.length.filter(|(ticket, _)| self.loaded.is_some_and(|l| l.0 == *ticket)).map(|l| l.1);
        let unmeasured = old.song.as_ref().is_some_and(|song| song.length.is_zero()) && measured.is_some();
        let same_song = old.song.as_ref().map(|s| s.id) == id && !unmeasured;
        let notice = self.notice.as_ref().map(|n| n.serial);
        if same_song
            && old.state == state
            && old.volume == self.volume
            && old.shuffle == self.queue.shuffle
            && old.repeat == self.queue.repeat
            && old.notice.as_ref().map(|n| n.serial) == notice
            && old.position.running == position.running
            && old.position.now().abs_diff(position.position) < DRIFT
        {
            return false;
        }
        self.version += 1;
        let mut song = if same_song { old.song.clone() } else { id.and_then(|s| self.library.song(s)) };
        if let (Some(song), Some(length)) = (song.as_mut().filter(|song| song.length.is_zero()), measured) {
            song.length = length;
        }
        let new = PlayerSnapshot {
            version: self.version,
            state,
            song,
            position,
            volume: self.volume,
            shuffle: self.queue.shuffle,
            repeat: self.queue.repeat,
            notice: self.notice.clone(),
        };
        *self.published.player.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(new);
        true
    }
}
