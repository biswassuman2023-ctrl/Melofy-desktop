//! The window with the demo library and a player that is only a clock: no sound.
//!
//!     cargo run -p melofy-ui --example preview --release -- --scene album-open

use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use melofy_api::*;

struct Inner {
    entries: Vec<QueueEntry>,
    at: usize,
    playing: bool,
    /// Time does not pass, so that two pictures of the same scene are equal.
    still: bool,
    position: Duration,
    since: Instant,
    volume: f32,
    shuffle: bool,
    repeat: Repeat,
    notice: Option<Notice>,
    sleep: Option<SleepTimer>,
    version: u64,
    ids: u64,
    /// For undo: the entries as they were before the last removal.
    before: Vec<QueueEntry>,
}

/// Keeps a queue and the time. Everything the window can ask for, and no audio.
struct ClockPlayer {
    library: Arc<dyn Library>,
    inner: Mutex<Inner>,
    notify: OnceLock<Box<dyn Fn() + Send + Sync>>,
}

impl ClockPlayer {
    fn new(library: Arc<dyn Library>) -> Arc<Self> {
        let inner = Inner {
            entries: Vec::new(),
            at: 0,
            playing: false,
            still: false,
            position: Duration::ZERO,
            since: Instant::now(),
            volume: 0.7,
            shuffle: false,
            repeat: Repeat::Off,
            notice: None,
            sleep: None,
            version: 1,
            ids: 0,
            before: Vec::new(),
        };
        let player = Arc::new(Self { library, inner: Mutex::new(inner), notify: OnceLock::new() });
        // Ends songs. Half a second is precise enough for a preview.
        let weak = Arc::downgrade(&player);
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_millis(500));
                let Some(player) = weak.upgrade() else { return };
                let ended = {
                    let inner = player.inner.lock().unwrap();
                    let length = player.song(&inner).map(|song| song.length);
                    inner.playing && length.is_some_and(|length| inner.now() >= length)
                };
                if ended {
                    player.send(Command::Next);
                }
            }
        });
        player
    }

    fn song(&self, inner: &Inner) -> Option<Song> {
        self.library.song(inner.entries.get(inner.at)?.song)
    }

    fn load(inner: &mut Inner, songs: &[SongId], origin: Origin, from: Option<SongId>) {
        inner.entries.clear();
        for song in songs {
            inner.ids += 1;
            inner.entries.push(QueueEntry { id: EntryId(inner.ids), song: *song, origin });
        }
        inner.at = songs.iter().position(|song| Some(*song) == from).unwrap_or(0);
        inner.seek(Duration::ZERO);
        inner.playing = true;
    }
}

impl Inner {
    fn now(&self) -> Duration {
        if self.playing && !self.still { self.position + self.since.elapsed() } else { self.position }
    }

    fn seek(&mut self, to: Duration) {
        self.position = to;
        self.since = Instant::now();
    }

    fn insert(&mut self, at: usize, song: SongId) {
        self.ids += 1;
        let entry = QueueEntry { id: EntryId(self.ids), song, origin: Origin::User };
        self.entries.insert(at.min(self.entries.len()), entry);
    }
}

impl Player for ClockPlayer {
    fn outputs(&self) -> Vec<OutputDevice> {
        let device = |name: &str| OutputDevice { id: name.into(), name: name.into() };
        vec![device("Speakers"), device("Headphones")]
    }

    fn send(&self, command: Command) {
        let mut guard = self.inner.lock().unwrap();
        let inner = &mut *guard;
        let now = inner.now();
        match command.clone() {
            Command::PlayAlbum { album, from } => {
                Self::load(inner, &self.library.album_songs(album), Origin::Album(album), from)
            }
            Command::PlayPlaylist { playlist, .. } => {
                Self::load(inner, &self.library.playlist_songs(playlist), Origin::Playlist(playlist), None)
            }
            Command::PlaySong(song) | Command::PlayRadio(song) => Self::load(inner, &[song], Origin::User, None),
            Command::PlaySongs(songs) => Self::load(inner, &songs, Origin::User, None),
            Command::QueueSongs { songs, next } => {
                let own = inner.entries.iter().skip(inner.at + 1).take_while(|e| e.origin == Origin::User).count();
                let place = inner.at + 1 + if next { 0 } else { own };
                songs.iter().enumerate().for_each(|(i, song)| inner.insert(place + i, *song));
            }
            Command::PlayNext(song) => inner.insert(inner.at + 1, song),
            Command::AddToQueue(song) => {
                let own = inner.entries.iter().skip(inner.at + 1).take_while(|e| e.origin == Origin::User).count();
                inner.insert(inner.at + 1 + own, song);
            }
            Command::RemoveFromQueue(id) => {
                inner.before = inner.entries.clone();
                inner.entries.retain(|entry| entry.id != id)
            }
            Command::JumpTo(id) => {
                inner.at = inner.entries.iter().position(|entry| entry.id == id).unwrap_or(inner.at);
                inner.seek(Duration::ZERO);
            }
            Command::ClearUpcoming => {
                inner.before = inner.entries.clone();
                inner.entries.truncate(inner.at + 1)
            }
            Command::UndoQueue => {
                if !inner.before.is_empty() {
                    inner.entries = std::mem::take(&mut inner.before)
                }
            }
            Command::TogglePlay | Command::Play | Command::Pause => {
                inner.seek(now);
                inner.playing = match command {
                    Command::Play => true,
                    Command::Pause => false,
                    _ => !inner.playing,
                } && !inner.entries.is_empty();
            }
            Command::Next => {
                if inner.at + 1 < inner.entries.len() {
                    inner.at += 1
                } else {
                    inner.playing = false
                }
                inner.seek(Duration::ZERO);
            }
            Command::Previous => {
                if now < Duration::from_secs(3) {
                    inner.at = inner.at.saturating_sub(1);
                }
                inner.seek(Duration::ZERO);
            }
            Command::SeekTo(to) => inner.seek(to),
            Command::SeekBy(seconds) => {
                let step = Duration::from_secs(seconds.unsigned_abs().into());
                inner.seek(if seconds < 0 { now.saturating_sub(step) } else { now + step });
            }
            Command::SetVolume(volume) => inner.volume = volume,
            Command::SetShuffle(on) => inner.shuffle = on,
            Command::SetRepeat(repeat) => inner.repeat = repeat,
            Command::Configure(_) => {}
            Command::Sleep(sleep) => {
                inner.sleep = sleep.map(|sleep| match sleep {
                    Sleep::After(time) => SleepTimer::At(Instant::now() + time),
                    Sleep::EndOfSong => SleepTimer::EndOfSong,
                })
            }
        }
        let silent = self.song(inner).is_some_and(|song| !song.playable);
        if silent && matches!(command, Command::PlayAlbum { .. } | Command::PlaySong(_) | Command::PlayPlaylist { .. })
        {
            let serial = inner.version;
            inner.notice = Some(Notice { serial, problem: Problem::DemoOnly, song: None });
        }
        inner.version += 1;
        drop(guard);
        if let Some(notify) = self.notify.get() {
            notify();
        }
    }

    fn player(&self) -> Arc<PlayerSnapshot> {
        let inner = self.inner.lock().unwrap();
        let song = self.song(&inner);
        Arc::new(PlayerSnapshot {
            version: inner.version,
            state: match (&song, inner.playing) {
                (None, _) => PlayState::Idle,
                (_, true) => PlayState::Playing,
                (_, false) => PlayState::Paused,
            },
            song,
            position: PositionRef {
                position: inner.position,
                at: inner.since,
                running: inner.playing && !inner.still,
                speed: 1.0,
            },
            volume: inner.volume,
            shuffle: inner.shuffle,
            repeat: inner.repeat,
            notice: inner.notice.clone(),
            sleep: inner.sleep,
        })
    }

    fn queue(&self) -> Arc<QueueSnapshot> {
        let inner = self.inner.lock().unwrap();
        Arc::new(QueueSnapshot {
            version: inner.version,
            current: inner.entries.get(inner.at).copied(),
            upcoming: inner.entries.iter().skip(inner.at + 1).copied().collect(),
        })
    }

    fn on_change(&self, notify: Box<dyn Fn() + Send + Sync>) {
        // One window, one listener.
        let _ = self.notify.set(notify);
    }
}

/// The generated library with a front page: shelves of its own songs and playlists.
struct Shop {
    demo: melofy_demo::DemoLibrary,
    lists: Arc<[PlaylistId]>,
}

const HOME: u32 = 1 << 31;
/// Lists from this number on are suggestions.
const WORDS_FROM: u32 = 50;
const WORDS: [&str; 5] = ["low tide radio", "low tide", "low light", "lowlands", "low and slow"];
const SHELVES: [&str; 5] = ["Quick picks", "Listen again", "Mixed for you", "New releases for you", "Quiet evenings"];

impl Shop {
    fn new(demo: melofy_demo::DemoLibrary) -> Self {
        let lists: Arc<[PlaylistId]> = demo.playlists("").iter().map(|id| PlaylistId(HOME + 100 + id.0)).collect();
        Self { demo, lists }
    }

    /// A shelf by its number, or a list of the generated library.
    fn inside(id: PlaylistId) -> Result<usize, PlaylistId> {
        match id.0.checked_sub(HOME) {
            Some(number @ 1..100) => Ok(number as usize - 1),
            Some(number @ 100..) => Err(PlaylistId(number - 100)),
            _ => Err(id),
        }
    }
}

impl Library for Shop {
    fn albums(&self, filter: &str, sort: Sort) -> Arc<[AlbumId]> {
        self.demo.albums(filter, sort)
    }
    fn songs(&self, filter: &str, sort: Sort) -> Arc<[SongId]> {
        self.demo.songs(filter, sort)
    }
    fn artists(&self, filter: &str) -> Arc<[ArtistId]> {
        self.demo.artists(filter)
    }
    fn playlists(&self, filter: &str) -> Arc<[PlaylistId]> {
        self.demo.playlists(filter)
    }
    fn album(&self, id: AlbumId) -> Option<Album> {
        self.demo.album(id)
    }
    fn song(&self, id: SongId) -> Option<Song> {
        self.demo.song(id)
    }
    fn artist(&self, id: ArtistId) -> Option<Artist> {
        self.demo.artist(id)
    }
    fn playlist(&self, id: PlaylistId) -> Option<Playlist> {
        match Self::inside(id) {
            Ok(shelf) => Some(Playlist {
                id,
                title: (*SHELVES.get(shelf).or_else(|| WORDS.get((shelf + 1).checked_sub(WORDS_FROM as usize)?))?)
                    .into(),
                songs: 0,
                bands: Vec::new(),
                covers: Vec::new(),
                note: "".into(),
            }),
            Err(list) => Some(Playlist { id, ..self.demo.playlist(list)? }),
        }
    }
    fn album_songs(&self, id: AlbumId) -> Arc<[SongId]> {
        self.demo.album_songs(id)
    }
    fn playlist_songs(&self, id: PlaylistId) -> Arc<[SongId]> {
        match Self::inside(id) {
            Ok(0) => (0..12).filter_map(|at| self.demo.album_songs(AlbumId(at * 3 + 1)).get(1).copied()).collect(),
            Ok(_) => Arc::default(),
            Err(list) => self.demo.playlist_songs(list),
        }
    }
    fn artist_albums(&self, id: ArtistId) -> Arc<[AlbumId]> {
        self.demo.artist_albums(id)
    }
    fn cover(&self, id: AlbumId, side: u32) -> Option<Cover> {
        self.demo.cover(id, side)
    }
    fn lyrics(&self, id: SongId) -> Option<Arc<Lyrics>> {
        // Those with word times look as if they came from the internet.
        let lyrics = self.demo.lyrics(id)?;
        let words = lyrics.timing == Timing::Word;
        Some(if words { Lyrics { source: "LRCLIB".into(), ..(*lyrics).clone() }.into() } else { lyrics })
    }
    fn file(&self, id: SongId) -> Option<std::path::PathBuf> {
        self.demo.file(id)
    }
    fn online(&self) -> Option<&dyn Online> {
        Some(self)
    }
}

impl Online for Shop {
    fn name(&self) -> &str {
        "YouTube Music"
    }
    fn home(&self) -> PlaylistId {
        PlaylistId(HOME)
    }
    fn find(&self, _: &str) -> PlaylistId {
        PlaylistId(HOME + 1)
    }
    fn find_songs(&self, _: &str) -> PlaylistId {
        PlaylistId(HOME + 1)
    }
    fn suggestions(&self, _: &str) -> PlaylistId {
        PlaylistId(HOME + WORDS_FROM - 1)
    }
    fn radio(&self, _: SongId) -> Option<PlaylistId> {
        None
    }
    fn lists(&self, id: PlaylistId) -> Arc<[PlaylistId]> {
        match id.0.wrapping_sub(HOME) {
            0 => (1..=SHELVES.len() as u32).map(|shelf| PlaylistId(HOME + shelf)).collect(),
            shelf if shelf == WORDS_FROM - 1 => {
                (0..WORDS.len() as u32).map(|word| PlaylistId(HOME + WORDS_FROM + word)).collect()
            }
            shelf @ 2..100 => {
                let mut lists = self.lists.to_vec();
                let from = (shelf as usize * 3) % lists.len();
                lists.rotate_left(from);
                lists.truncate(8);
                lists.into()
            }
            _ => Arc::default(),
        }
    }
    fn state(&self, _: PlaylistId) -> ListState {
        ListState::Ready
    }
    fn is_search(&self, id: PlaylistId) -> bool {
        (HOME + WORDS_FROM..HOME + 100).contains(&id.0)
    }
    fn reload(&self, _: PlaylistId) {}
    fn account(&self) -> &dyn Account {
        self
    }
    fn owner(&self, _: PlaylistId) -> Owner {
        Owner::Service
    }
    fn transfer(&self) -> Transfer {
        let missing = vec![("Low Tide".into(), "Ann Bell".into())];
        Transfer { running: true, total: 240, left: 88, missing, missing_count: 1, problem: None }
    }
    fn problem(&self, _: SongId) -> Option<Problem> {
        None
    }
    fn lyrics_problem(&self, _: SongId) -> Option<Problem> {
        None
    }
}

/// The state that a new user sees.
impl Account for Shop {
    fn account_state(&self) -> AccountState {
        AccountState::default()
    }
    fn set_key(&self, _: &str, _: &str) {}
    fn sign_in(&self) {}
    fn cancel(&self) {}
    fn sign_out(&self) {}
}

/// A new version that has just been found.
struct Newer;

impl Updates for Newer {
    fn state(&self) -> UpdateState {
        UpdateState {
            stage: UpdateStage::Found,
            version: "1.1.0".into(),
            notes: "Smart shuffle, and faster searching.".into(),
            problem: None,
            installed: true,
        }
    }
    fn look(&self) {}
    fn install(&self) {}
    fn page(&self) -> String {
        String::new()
    }
    fn on_change(&self, _: Box<dyn Fn() + Send + Sync>) {}
}

struct Room;

impl Extras for Room {
    fn configure(&self, _: &Settings) {}
    fn discord(&self) -> DiscordState {
        DiscordState::Connected
    }
    fn last_fm(&self) -> &dyn Account {
        self
    }
    fn together(&self) -> TogetherState {
        TogetherState {
            stage: TogetherStage::Host,
            invitation: "http://192.168.1.5:47600/ABC234".into(),
            people: ["Dana", "Kim", "Robin"].map(Into::into).into(),
            ..TogetherState::default()
        }
    }
    fn start_together(&self, _: &str, _: &str) {}
    fn join_together(&self, _: &str, _: &str) {}
    fn leave_together(&self) {}
    fn ask_host(&self, _: &[SongId]) -> bool {
        false
    }
    fn on_change(&self, _: Box<dyn Fn() + Send + Sync>) {}
}

impl Account for Room {
    fn account_state(&self) -> AccountState {
        AccountState { stage: AccountStage::SignedIn, name: "dana".into(), problem: None }
    }
    fn set_key(&self, _: &str, _: &str) {}
    fn sign_in(&self) {}
    fn cancel(&self) {}
    fn sign_out(&self) {}
}

fn main() -> melofy_ui::Result<()> {
    let (options, rest) = melofy_ui::Options::from_args(std::env::args().skip(1))?;
    if rest.iter().any(|arg| arg == "--help") {
        println!(
            "{}\n  --paused | --stopped     state of the player at the start\n  --still                  time does not pass\n  --online                 with a front page, as from an online service",
            melofy_ui::Options::HELP
        );
        return Ok(());
    }
    let demo = melofy_demo::DemoLibrary::new(None);
    let library: Arc<dyn Library> =
        if rest.iter().any(|arg| arg == "--online") { Arc::new(Shop::new(demo)) } else { Arc::new(demo) };
    let player = ClockPlayer::new(library.clone());
    player.inner.lock().unwrap().still = rest.iter().any(|arg| arg == "--still");
    if !rest.iter().any(|arg| arg == "--stopped") {
        // The second album is "Low Tide Radio", as in the concept picture.
        let album = library.albums("", Sort::RecentlyAdded).get(1).copied().unwrap_or(AlbumId(1));
        let from = library.album_songs(album).get(1).copied();
        player.send(Command::PlayAlbum { album, from });
        player.send(Command::SeekTo(Duration::from_secs(80)));
        player.inner.lock().unwrap().notice = None;
        if rest.iter().any(|arg| arg == "--paused") {
            player.send(Command::Pause);
        }
    }
    // The room of a host, in which nobody is.
    let extras: Option<Arc<dyn Extras>> = library.online().map(|_| Arc::new(Room) as Arc<dyn Extras>);
    let updates: Option<Arc<dyn Updates>> = Some(Arc::new(Newer));
    let more = melofy_ui::More { extras, updates };
    melofy_ui::run(player, library, Arc::new(melofy_core::SettingsService::temporary()), more, options)
}
