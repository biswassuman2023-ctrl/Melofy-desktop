//! The language between the core and its clients (window, tests, player program).
//!
//! Clients send [`Command`]s and read immutable, versioned snapshots. They hold no truth of their
//! own. Position is not a stream of events: see [`PositionRef`].

mod account;
mod extras;
mod online;
mod settings;
mod updates;

pub use account::*;
pub use extras::*;
pub use online::*;
pub use settings::*;
pub use updates::*;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SongId(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AlbumId(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ArtistId(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PlaylistId(pub u32);
/// One entry of the queue. The same song can be queued twice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EntryId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

// ---- Library ---------------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Album {
    pub id: AlbumId,
    pub title: Arc<str>,
    pub artist: Arc<str>,
    pub artist_id: ArtistId,
    /// Zero if unknown.
    pub year: u16,
    pub songs: u32,
    /// Stands in for the cover, already adjusted so that `on_spine` has a contrast of 4.5 or more.
    pub spine: Rgb,
    pub on_spine: Rgb,
}

#[derive(Clone, Debug)]
pub struct Song {
    pub id: SongId,
    pub title: Arc<str>,
    pub artist: Arc<str>,
    pub album: AlbumId,
    pub album_title: Arc<str>,
    pub track: u16,
    pub length: Duration,
    /// Silent library entries of the prototype have no file and say so.
    pub playable: bool,
}

#[derive(Clone, Debug)]
pub struct Artist {
    pub id: ArtistId,
    pub name: Arc<str>,
    pub albums: u32,
}

#[derive(Clone, Debug)]
pub struct Playlist {
    pub id: PlaylistId,
    pub title: Arc<str>,
    pub songs: u32,
    /// Up to four colours of the albums inside.
    pub bands: Vec<Rgb>,
    /// Up to four albums whose covers stand for the list.
    pub covers: Vec<AlbumId>,
    /// Shown instead of the number of songs, for lists whose songs are not known yet.
    pub note: Arc<str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Sort {
    #[default]
    RecentlyAdded,
    Title,
    Artist,
    Year,
}

/// Square, tightly packed RGBA with 8 bits per channel.
#[derive(Clone)]
pub struct Cover {
    pub side: u32,
    pub rgba: Arc<[u8]>,
    /// Strong colours of the picture. The first stands in for a cover that is not loaded yet.
    pub fields: [Rgb; 3],
}

/// Read access to the library. Lists of IDs are cheap (four bytes per row); details are asked for
/// visible rows only.
pub trait Library: Send + Sync {
    /// `filter` is matched without case against title and artist. Empty means everything.
    fn albums(&self, filter: &str, sort: Sort) -> Arc<[AlbumId]>;
    fn songs(&self, filter: &str, sort: Sort) -> Arc<[SongId]>;
    fn artists(&self, filter: &str) -> Arc<[ArtistId]>;
    fn playlists(&self, filter: &str) -> Arc<[PlaylistId]>;
    fn album(&self, id: AlbumId) -> Option<Album>;
    fn song(&self, id: SongId) -> Option<Song>;
    fn artist(&self, id: ArtistId) -> Option<Artist>;
    fn playlist(&self, id: PlaylistId) -> Option<Playlist>;
    fn album_songs(&self, id: AlbumId) -> Arc<[SongId]>;
    fn playlist_songs(&self, id: PlaylistId) -> Arc<[SongId]>;
    fn artist_albums(&self, id: ArtistId) -> Arc<[AlbumId]>;
    /// Takes some milliseconds: call it from a worker, not from the interface thread.
    fn cover(&self, id: AlbumId, side: u32) -> Option<Cover>;
    /// Can ask a service on the internet: call it from a worker that may wait for seconds.
    fn lyrics(&self, id: SongId) -> Option<Arc<Lyrics>>;
    /// Where the song can be read, for the entries that are playable.
    fn file(&self, id: SongId) -> Option<PathBuf>;

    /// A text in one line that stands for the song after a restart as well.
    fn lasting_name(&self, id: SongId) -> Option<String> {
        self.song(id).map(|song| song.id.0.to_string())
    }
    fn song_named(&self, name: &str) -> Option<SongId> {
        name.parse().ok().map(SongId).filter(|id| self.song(*id).is_some())
    }

    /// The online part, if this library has one.
    fn online(&self) -> Option<&dyn Online> {
        None
    }

    /// `None` for a library that never changes.
    fn status(&self) -> Option<LibraryStatus> {
        None
    }
    fn manage(&self, _command: LibraryCommand) {}
    /// Called from a library thread after [`Library::status`] has changed. Must return quickly.
    fn on_change(&self, _notify: Box<dyn Fn() + Send + Sync>) {}
}

/// The music folders are only read. Forgetting one deletes nothing from the disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LibraryCommand {
    AddFolder(PathBuf),
    ForgetFolder(PathBuf),
    /// Looks for new, changed and missing files in every folder.
    Rescan,
    /// Leaves songs with explicit words out of every online list.
    HideExplicit(bool),
    /// Looks on the internet for lyrics that the files do not have. Off until this is said.
    OnlineLyrics(bool),
    /// The song has begun to sound.
    Heard(SongId),
    /// Writes down what is heard. Off until this is said.
    KeepHistory(bool),
    ClearHistory,
    /// Brings back what the last `ClearHistory` took away.
    UndoHistory,
    /// Reads the lists in this folder, which come from Spotify, and looks for their songs.
    Transfer(PathBuf),
    /// Goes on with it, or stops it until later.
    KeepLooking(bool),
    /// Forgets the songs that were not found.
    DropMissing,
    /// Deletes a playlist that is kept on this computer.
    DeletePlaylist(PlaylistId),
    UndoPlaylist,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LibraryStatus {
    /// Another number means that lists and details may have changed.
    pub version: u64,
    pub folders: Vec<MusicFolder>,
    /// While files are being read.
    pub scan: Option<ScanProgress>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MusicFolder {
    pub path: PathBuf,
    /// False while its disk is not connected. Its songs stay in the library.
    pub available: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScanProgress {
    pub done: u32,
    /// Zero until the files are counted.
    pub total: u32,
}

// ---- Lyrics ----------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Timing {
    /// Text without times.
    #[default]
    None,
    Line,
    Word,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lyrics {
    pub timing: Timing,
    pub lines: Vec<LyricLine>,
    /// The service they come from, for the line below them. Empty for the user's own files.
    pub source: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LyricLine {
    pub start: Duration,
    pub end: Duration,
    pub text: String,
    /// Empty unless the file has word times. The texts joined give `text`, spaces included.
    pub words: Vec<LyricWord>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LyricWord {
    pub start: Duration,
    pub end: Duration,
    pub text: String,
}

// ---- Commands --------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Replaces the queue with the album and starts at `from`, or at the first song.
    PlayAlbum {
        album: AlbumId,
        from: Option<SongId>,
    },
    /// Starts at this place of the list, or at the first song with audio. The rest of a list that
    /// is still being read follows by itself.
    PlayPlaylist {
        playlist: PlaylistId,
        from: Option<usize>,
    },
    /// An online song at once, followed by songs that go with it.
    PlayRadio(SongId),
    /// Replaces the queue with one song.
    PlaySong(SongId),
    /// Inserts directly after the current song.
    PlayNext(SongId),
    /// Appends after everything the user added before.
    AddToQueue(SongId),
    /// Replaces the queue with these songs, in this order.
    PlaySongs(Arc<[SongId]>),
    /// Many songs in one step: directly after the current one, or behind what the user added.
    QueueSongs {
        songs: Arc<[SongId]>,
        next: bool,
    },
    RemoveFromQueue(EntryId),
    JumpTo(EntryId),
    /// Removes everything after the current song.
    ClearUpcoming,
    /// Brings back what the last `RemoveFromQueue` or `ClearUpcoming` took away.
    UndoQueue,
    TogglePlay,
    Play,
    Pause,
    Next,
    /// Back to the start of the song, or to the previous song within its first three seconds.
    Previous,
    SeekTo(Duration),
    /// Seconds, negative for back.
    SeekBy(i32),
    /// 0.0 to 1.0
    SetVolume(f32),
    SetShuffle(bool),
    SetRepeat(Repeat),
    /// The settings have changed. The player takes what concerns it.
    Configure(Box<Settings>),
    /// `None` stops the timer.
    Sleep(Option<Sleep>),
}

/// When the music stops by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sleep {
    After(Duration),
    EndOfSong,
}

// ---- Snapshots -------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PlayState {
    /// Nothing loaded.
    #[default]
    Idle,
    /// Playing was asked for, and audio is being fetched.
    Buffering,
    Playing,
    Paused,
}

/// "Position P at time T". Clients calculate the current value when they draw.
#[derive(Clone, Copy, Debug)]
pub struct PositionRef {
    pub position: Duration,
    pub at: Instant,
    pub running: bool,
    /// Seconds of the song in one second.
    pub speed: f32,
}

impl PositionRef {
    pub fn now(&self) -> Duration {
        if !self.running {
            self.position
        } else if self.speed == 1.0 {
            self.position + self.at.elapsed()
        } else {
            self.position + self.at.elapsed().mul_f32(self.speed)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    NotFound,
    NoAccess,
    NeedsSignIn,
    NotPermitted,
    Offline,
    /// The service wants to be left alone for a while.
    Busy,
    /// The service gives this visitor only the beginning of songs.
    Withheld,
    Unsupported,
    Damaged,
    /// Played, but the file ended early.
    CutOff,
    /// A silent entry of the generated library.
    DemoOnly,
    OutputLost,
}

/// A message for the user. A new serial number means a new message.
#[derive(Clone, Debug)]
pub struct Notice {
    pub serial: u64,
    pub problem: Problem,
    pub song: Option<Arc<str>>,
}

#[derive(Clone, Debug)]
pub struct PlayerSnapshot {
    pub version: u64,
    pub state: PlayState,
    pub song: Option<Song>,
    pub position: PositionRef,
    pub volume: f32,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub notice: Option<Notice>,
    pub sleep: Option<SleepTimer>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SleepTimer {
    At(Instant),
    EndOfSong,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    User,
    Album(AlbumId),
    Playlist(PlaylistId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueueEntry {
    pub id: EntryId,
    pub song: SongId,
    pub origin: Origin,
}

/// The current entry and what follows, in playing order.
#[derive(Clone, Debug, Default)]
pub struct QueueSnapshot {
    pub version: u64,
    pub current: Option<QueueEntry>,
    pub upcoming: Arc<[QueueEntry]>,
}

/// The core as clients see it.
pub trait Player: Send + Sync {
    fn send(&self, command: Command);
    fn player(&self) -> Arc<PlayerSnapshot>;
    fn queue(&self) -> Arc<QueueSnapshot>;
    /// Where the sound can go. Takes some milliseconds: call it from a worker.
    fn outputs(&self) -> Vec<OutputDevice> {
        Vec::new()
    }
    /// Called from a core thread after any snapshot has changed. Must return quickly.
    fn on_change(&self, notify: Box<dyn Fn() + Send + Sync>);
}
