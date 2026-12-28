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
            position: PositionRef { position: inner.position, at: inner.since, running: inner.playing && !inner.still },
            volume: inner.volume,
            shuffle: inner.shuffle,
            repeat: inner.repeat,
            notice: inner.notice.clone(),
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

fn main() -> melofy_ui::Result<()> {
    // The component sheet instead of the window: --sheet PAGE [--appearance light] [--size WxH] [--snapshot FILE]
    if std::env::args().any(|arg| arg == "--sheet") {
        return melofy_ui::run_sheet(
            Arc::new(melofy_demo::DemoLibrary::new(None)),
            melofy_ui::SheetOptions::from_args(std::env::args().skip(1))?,
        );
    }
    let (options, rest) = melofy_ui::Options::from_args(std::env::args().skip(1))?;
    if rest.iter().any(|arg| arg == "--help") {
        println!(
            "{}\n  --paused | --stopped     state of the player at the start\n  --still                  time does not pass",
            melofy_ui::Options::HELP
        );
        return Ok(());
    }
    let library: Arc<dyn Library> = Arc::new(melofy_demo::DemoLibrary::new(None));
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
    melofy_ui::run(player, library, Arc::new(melofy_core::SettingsService::temporary()), options)
}
