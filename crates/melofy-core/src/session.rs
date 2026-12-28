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
use melofy_engine::{Config, Engine, Event, OpenSource, OutputBackend, Reason, Sound, State, Track, Warning};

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
const PAUSE_BETWEEN: Duration = Duration::from_secs(1);
/// The sleep timer turns the music down over this time.
const FALL_ASLEEP: Duration = Duration::from_secs(12);
const FALL_STEP: Duration = Duration::from_millis(100);
/// Songs of this computer that are added at once when the queue has ended.
const MORE_SONGS: usize = 25;
/// Entries of the queue that are remembered for the next start.
const KEEP_BEFORE: usize = 20;
const KEEP_AFTER: usize = 200;
/// The place in the song is remembered this often.
const KEEP_PLACE: Duration = Duration::from_secs(15);
const QUEUE: &str = "queue";
const PLACE: &str = "queue place";
/// A list of an earlier start, whose number means nothing any more.
const LOST_LIST: PlaylistId = PlaylistId(u32::MAX);

/// Finds the audio of a song. `None` for entries without audio.
pub type Resolve = dyn Fn(SongId) -> Option<Arc<OpenSource>> + Send + Sync;

enum Message {
    Command(Command),
    Event(Event),
    /// The library has changed.
    Library,
    Remember(Arc<dyn SettingStorage>),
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
    /// Songs that are in the queue already are left out.
    only_new: bool,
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
                position: PositionRef { position: Duration::ZERO, at: Instant::now(), running: false, speed: 1.0 },
                volume,
                shuffle: false,
                repeat: Repeat::Off,
                notice: None,
                sleep: None,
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
            // Until the settings are known, nothing happens that nobody has asked for.
            settings: Settings { autoplay: false, resume: false, device: None, ..Settings::default() },
            storage: None,
            place: None,
            place_kept: Instant::now(),
            tried: None,
            sleep: None,
            asleep: 1.0,
        };
        let thread = std::thread::Builder::new().name("melofy-session".into()).spawn(move || worker.run(&messages))?;
        Ok(Self { inbox, published, thread: Some(thread) })
    }

    /// Keeps the queue there from now on, and brings back the last one if the settings say so. Send
    /// the settings first.
    pub fn remember(&self, storage: Arc<dyn SettingStorage>) {
        let _ = self.inbox.send(Message::Remember(storage));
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

    fn outputs(&self) -> Vec<OutputDevice> {
        let found = melofy_engine::devices().into_iter();
        found.map(|device| OutputDevice { id: device.id, name: device.name }).collect()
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

fn sound(settings: &Settings) -> Sound {
    Sound {
        bands: settings.equaliser.then_some(settings.bands),
        balance: settings.balance,
        mono: settings.mono,
        level: settings.same_loudness,
        between: match settings.between {
            Between::Gapless => melofy_engine::Between::Gapless,
            Between::Blend => melofy_engine::Between::Blend(Duration::from_secs_f32(settings.blend_seconds)),
            Between::Pause => melofy_engine::Between::Silence(PAUSE_BETWEEN),
        },
        speed: settings.speed,
        skip_silence: settings.skip_silence,
        soft_pause: settings.soft_pause,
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
    settings: Settings,
    /// Where the queue is kept for the next start.
    storage: Option<Arc<dyn SettingStorage>>,
    /// The entry of an earlier start, and the place in it. Nothing is loaded for it yet.
    place: Option<(EntryId, Duration)>,
    place_kept: Instant,
    /// The song for which similar ones were looked for already.
    tried: Option<EntryId>,
    sleep: Option<SleepTimer>,
    /// How far the sleep timer has turned the music down. 1.0: not at all.
    asleep: f32,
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
                Ok(Message::Remember(storage)) => {
                    if self.settings.resume && self.queue.current().is_none() {
                        self.bring_back(&*storage);
                    }
                    self.storage = Some(storage);
                }
                Err(RecvTimeoutError::Timeout) => {}
                Ok(Message::Quit) | Err(RecvTimeoutError::Disconnected) => return self.keep_place(),
            }
            self.watch_sleep();
            self.publish();
        }
    }

    fn patience(&self) -> Option<Duration> {
        let usual = match self.state {
            State::Playing if self.engine.clock().running => Some(REANCHOR),
            State::Playing => Some(SOON),
            _ => None,
        };
        let Some(SleepTimer::At(end)) = self.sleep else { return usual };
        let left = end.saturating_duration_since(Instant::now());
        // Small steps while it becomes quieter, and otherwise just when that begins.
        let step = left.checked_sub(FALL_ASLEEP).filter(|left| !left.is_zero()).unwrap_or(FALL_STEP);
        Some(usual.map_or(step, |usual| usual.min(step)))
    }

    // ---- Sleep timer -------------------------------------------------------------------------

    fn set_sleep(&mut self, sleep: Option<Sleep>) {
        self.sleep = sleep.map(|sleep| match sleep {
            Sleep::After(time) => SleepTimer::At(Instant::now() + time),
            Sleep::EndOfSong => SleepTimer::EndOfSong,
        });
        self.wake();
        // At the end of the song nothing may follow, or it may again.
        self.plan_next();
    }

    fn wake(&mut self) {
        self.asleep = 1.0;
        self.engine.set_volume(gain(self.volume));
    }

    fn watch_sleep(&mut self) {
        let Some(SleepTimer::At(end)) = self.sleep else { return };
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            self.sleep = None;
            // The volume comes back with the next "play", when nobody hears the step.
            self.pause();
        } else if left < FALL_ASLEEP {
            self.asleep = left.as_secs_f32() / FALL_ASLEEP.as_secs_f32();
            self.engine.set_volume(gain(self.volume * self.asleep));
        }
    }

    // ---- The next start ----------------------------------------------------------------------

    /// One line for the queue itself, then one for each entry.
    fn keep_queue(&self) {
        let Some(storage) = &self.storage else { return };
        let (entries, at) = self.queue.around(KEEP_BEFORE, KEEP_AFTER);
        let shuffle = if self.queue.shuffle { "shuffle" } else { "order" };
        let repeat = match self.queue.repeat {
            Repeat::Off => "off",
            Repeat::All => "all",
            Repeat::One => "one",
        };
        // Entries that cannot be named are left out, and must not move the current one.
        let mut place = at;
        let mut text = String::new();
        for (i, entry) in entries.iter().enumerate() {
            let origin = match entry.origin {
                Origin::User => "user".into(),
                Origin::Album(album) if !album.is_online() => format!("album {}", album.0),
                Origin::Playlist(list) if !list.is_online() => format!("list {}", list.0),
                Origin::Album(_) | Origin::Playlist(_) => "lost".into(),
            };
            match self.library.lasting_name(entry.song) {
                Some(name) => text += &format!("\n{origin}|{name}"),
                None if i < at => place -= 1,
                None => {}
            }
        }
        storage.save(QUEUE, format!("{place} {shuffle} {repeat}{text}"));
        self.keep_place();
    }

    fn keep_place(&self) {
        let Some(storage) = &self.storage else { return };
        let place = match (self.loaded, self.place) {
            (Some(_), _) => self.engine.clock().position,
            (None, Some((_, place))) => place,
            (None, None) => Duration::ZERO,
        };
        storage.save(PLACE, place.as_millis().to_string());
    }

    fn bring_back(&mut self, storage: &dyn SettingStorage) {
        let Some(text) = storage.load(QUEUE) else { return };
        let mut lines = text.lines();
        let mut head = lines.next().unwrap_or_default().split(' ');
        let at: usize = head.next().and_then(|at| at.parse().ok()).unwrap_or(0);
        let shuffle = head.next() == Some("shuffle");
        let repeat = match head.next() {
            Some("all") => Repeat::All,
            Some("one") => Repeat::One,
            _ => Repeat::Off,
        };
        let (mut songs, mut place) = (Vec::new(), None);
        for (i, line) in lines.enumerate() {
            let Some((origin, name)) = line.split_once('|') else { continue };
            // Files may be gone since then.
            let Some(song) = self.library.song_named(name) else { continue };
            let number = |prefix: &str| origin.strip_prefix(prefix).and_then(|number| number.parse().ok());
            let origin = match (number("album "), number("list ")) {
                (Some(album), _) => Origin::Album(AlbumId(album)),
                (_, Some(list)) => Origin::Playlist(PlaylistId(list)),
                _ if origin == "user" => Origin::User,
                _ => Origin::Playlist(LOST_LIST),
            };
            if i == at {
                place = Some(songs.len());
            }
            songs.push((song, origin));
        }
        self.queue.shuffle = shuffle;
        self.queue.repeat = repeat;
        self.queue.restore(&songs, place.unwrap_or(0));
        let stored = storage.load(PLACE).and_then(|text| text.parse().ok()).map(Duration::from_millis);
        // The place belongs to the song that was playing, not to one that takes its turn.
        let from = stored.filter(|_| place.is_some()).unwrap_or_default();
        self.place = self.queue.current().map(|entry| (entry.id, from));
    }

    fn configure(&mut self, new: Settings) {
        let old = std::mem::replace(&mut self.settings, new);
        self.engine.set_sound(sound(&self.settings));
        if old.device != self.settings.device {
            self.engine.set_device(self.settings.device.as_ref().map(|device| device.id.clone()));
        }
        if self.settings.autoplay && !old.autoplay {
            self.tried = None;
        }
        self.plan_next();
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
                // Who wants nothing to follow gets no similar songs either.
                self.tried = self.queue.current().map(|entry| entry.id);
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
            Command::SeekTo(to) => self.seek(to),
            Command::SeekBy(seconds) => {
                let now = self.place.map_or_else(|| self.engine.clock().position, |(_, place)| place);
                let by = Duration::from_secs(u64::from(seconds.unsigned_abs()));
                self.seek(if seconds < 0 { now.saturating_sub(by) } else { now + by });
            }
            Command::Configure(settings) => self.configure(*settings),
            Command::Sleep(sleep) => self.set_sleep(sleep),
            Command::SetVolume(v) => {
                self.volume = if v.is_finite() { v.clamp(0.0, 1.0) } else { self.volume };
                self.engine.set_volume(gain(self.volume * self.asleep));
            }
            Command::SetShuffle(on) => {
                self.queue.set_shuffle(on);
                self.plan_next();
                self.keep_queue();
            }
            Command::SetRepeat(repeat) => {
                self.queue.set_repeat(repeat);
                self.plan_next();
                self.keep_queue();
            }
        }
    }

    fn seek(&mut self, to: Duration) {
        match &mut self.place {
            // Not loaded yet: it will begin there.
            Some((_, place)) => *place = to,
            None => self.engine.seek(to),
        }
    }

    fn state_of(&self, list: PlaylistId) -> ListState {
        self.library.online().filter(|_| list.is_online()).map_or(ListState::Ready, |online| online.state(list))
    }

    fn play_playlist(&mut self, list: PlaylistId, from: Option<usize>) {
        let songs = self.library.playlist_songs(list);
        self.start_list(&songs, Origin::Playlist(list), from);
        self.growing = Some(Growing { list, known: songs.len(), from, radio: None, only_new: false });
        self.grow();
    }

    fn play_radio(&mut self, song: SongId) {
        let Some(list) = self.library.online().and_then(|online| online.radio(song)) else {
            return self.start_list(&[song], Origin::User, Some(0));
        };
        self.start_list(&[song], Origin::Playlist(list), Some(0));
        self.growing = Some(Growing { list, known: 1, from: None, radio: Some(song), only_new: false });
        self.grow();
    }

    /// The queue ends with the current song: finds similar ones, once for each song. True if some
    /// were added at once; songs of the online service follow later.
    fn find_more(&mut self) -> bool {
        let Some(entry) = self.queue.current() else { return false };
        let wanted = self.settings.autoplay && self.queue.repeat == Repeat::Off && self.growing.is_none();
        if !wanted || self.tried == Some(entry.id) {
            return false;
        }
        self.tried = Some(entry.id);
        if entry.song.is_online() {
            if let Some(list) = self.library.online().and_then(|online| online.radio(entry.song)) {
                let radio = Some(entry.song);
                self.growing = Some(Growing { list, known: 1, from: None, radio, only_new: true });
                self.grow();
            }
            return false;
        }
        let Some(song) = self.library.song(entry.song) else { return false };
        let others = |list: Arc<[SongId]>, queue: &Queue| -> Vec<SongId> {
            list.iter().copied().filter(|id| !queue.holds(*id)).collect()
        };
        let mut same = others(self.library.songs(&song.artist, Sort::default()), &self.queue);
        same.retain(|id| self.library.song(*id).is_some_and(|other| other.artist == song.artist && other.playable));
        let mut rest = others(self.library.songs("", Sort::default()), &self.queue);
        let mut more = Vec::new();
        while more.len() < MORE_SONGS {
            // Every second one by the same artist, as long as there are any.
            let from = if more.len() % 2 == 0 && !same.is_empty() || rest.is_empty() { &mut same } else { &mut rest };
            let Some(found) = self.queue.any_of(from) else { break };
            if !more.contains(&found) && self.has_audio(found) {
                more.push(found);
            }
        }
        self.queue.extend(&more, Origin::Playlist(LOST_LIST));
        !more.is_empty()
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
            let mut new = songs.get(growing.known..).unwrap_or_default().to_vec();
            new.retain(|song| !growing.only_new || !self.queue.holds(*song));
            if !new.is_empty() {
                self.queue.extend(&new, Origin::Playlist(growing.list));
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
        if self.asleep < 1.0 {
            self.wake();
        }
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
        self.keep_place();
    }

    fn stop(&mut self) {
        self.engine.stop();
        self.stopped = self.last_ticket;
        self.loaded = None;
        self.next = None;
        self.wants_play = false;
    }

    /// True if both stand side by side on an album.
    fn follows(&self, before: Option<QueueEntry>, entry: QueueEntry) -> bool {
        let song = |id| self.library.song(id);
        let Some((a, b)) = before.and_then(|before| song(before.song)).zip(song(entry.song)) else { return false };
        a.album == b.album && a.album_title == b.album_title && a.track > 0 && b.track == a.track + 1
    }

    fn track(&mut self, entry: QueueEntry, follows: bool) -> Option<Track> {
        let open = (self.resolve)(entry.song)?;
        self.last_ticket += 1;
        self.tickets.push_back((self.last_ticket, entry.id));
        if self.tickets.len() > REMEMBERED {
            self.tickets.pop_front();
        }
        Some(Track { ticket: self.last_ticket, open, follows })
    }

    /// Hands the current entry to the engine.
    fn play_current(&mut self, and_play: bool) {
        let Some(entry) = self.queue.current() else { return };
        let prepared = self.next.filter(|n| n.1 == entry.id);
        let track = match prepared {
            // The engine keeps its prepared song when it sees the same ticket again.
            Some((ticket, _)) => (self.resolve)(entry.song).map(|open| Track { ticket, open, follows: false }),
            None => self.track(entry, false),
        };
        self.next = None;
        let from = self.place.take().filter(|(id, _)| *id == entry.id).map_or(Duration::ZERO, |(_, place)| place);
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
        self.engine.load(track, from);
        if and_play {
            self.engine.play();
        }
        self.plan_next();
    }

    /// Tells the engine what follows. Does nothing if that is still the same entry.
    fn plan_next(&mut self) {
        let Some(loaded) = self.loaded else { return };
        loop {
            let last = self.sleep == Some(SleepTimer::EndOfSong);
            let mut wanted = self.queue.following().filter(|_| !last);
            if wanted.is_none() && !last && self.find_more() {
                wanted = self.queue.following();
            }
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
            let follows = self.follows(self.queue.current(), entry);
            match self.track(entry, follows) {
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
            Event::Ended if self.sleep == Some(SleepTimer::EndOfSong) => {
                self.sleep = None;
                self.loaded = None;
                self.wants_play = false;
                // The next song waits at its beginning.
                if let Some(entry) = self.queue.following() {
                    self.queue.go_to(entry.id);
                    self.place = self.queue.current().map(|entry| (entry.id, Duration::ZERO));
                }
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
        drop(slot);
        self.keep_queue();
        true
    }

    fn publish_player(&mut self) -> bool {
        let old = self.published.player.read().unwrap_or_else(PoisonError::into_inner).clone();
        let clock = self.engine.clock();
        let ours = clock.ticket.is_some() && clock.ticket == self.loaded.map(|l| l.0);
        // A song of an earlier start waits where it was left.
        let waiting = self.place.filter(|_| self.loaded.is_none()).map(|(_, place)| place);
        let position = PositionRef {
            // Between two songs, the clock may already or still belong to the other one.
            position: if ours { clock.position } else { waiting.unwrap_or_default() },
            at: Instant::now(),
            running: ours && clock.running,
            speed: self.settings.speed,
        };
        if self.place_kept.elapsed() > KEEP_PLACE && (position.running || self.state == State::Paused) {
            self.place_kept = Instant::now();
            self.keep_place();
        }
        let state = match (self.loaded, self.wants_play, self.state) {
            // The last known song has ended, and more of the list is on its way.
            (None, true, _) if self.growing.is_some() => PlayState::Buffering,
            (None, ..) if waiting.is_some() => PlayState::Paused,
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
            && old.sleep == self.sleep
            && old.position.running == position.running
            && old.position.speed == position.speed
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
            sleep: self.sleep,
        };
        *self.published.player.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(new);
        true
    }
}
