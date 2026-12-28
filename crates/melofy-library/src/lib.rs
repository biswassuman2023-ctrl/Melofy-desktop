//! The music on this computer. Music folders are only read; everything Melofy knows about them is
//! in one database file.
//!
//! One thread owns the database and does all the slow work. It publishes an [`Index`] that never
//! changes; whoever reads takes the newest one and is never held up by a scan.

mod index;
pub mod picture;
mod scan;
mod store;
mod worker;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::thread::JoinHandle;
use std::{fmt, fs};

use melofy_api::*;
use melofy_content::{lyrics, tags, text};

use index::Index;
use store::Store;
use worker::{Message, Worker};

const DATABASE: &str = "melofy.db";
/// The longest songs with times for every word stay far below this.
const MAX_LYRICS: u64 = 512 * 1024;
/// How many songs of an album are searched for a picture.
const PICTURE_SONGS: usize = 3;

#[derive(Debug)]
pub enum Error {
    /// The database was written by a newer Melofy. It is not touched.
    Newer,
    Database(rusqlite::Error),
    System(std::io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Newer => f.write_str("the library belongs to a newer version of Melofy"),
            Self::Database(error) => write!(f, "the library cannot be opened: {error}"),
            Self::System(error) => write!(f, "the library folder cannot be used: {error}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Self::Database(error)
    }
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::System(error)
    }
}

type Listener = Box<dyn Fn() + Send + Sync>;

/// What the library's thread shows to the others.
#[derive(Default)]
struct Shared {
    index: RwLock<Arc<Index>>,
    status: Mutex<LibraryStatus>,
    listeners: Mutex<Vec<Listener>>,
    /// Messages not yet handled. A scan stops for them.
    waiting: AtomicUsize,
}

impl Shared {
    fn index(&self) -> Arc<Index> {
        self.index.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn publish(&self, index: Index) {
        *self.index.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(index);
        self.tell(|status| status.version += 1);
    }

    /// Changes the status and calls the listeners, if there is something new.
    fn tell(&self, change: impl FnOnce(&mut LibraryStatus)) {
        let mut status = self.status.lock().unwrap_or_else(PoisonError::into_inner);
        let before = status.clone();
        change(&mut status);
        let same = *status == before;
        drop(status);
        if !same {
            self.listeners.lock().unwrap_or_else(PoisonError::into_inner).iter().for_each(|listener| listener());
        }
    }
}

pub struct LocalLibrary {
    shared: Arc<Shared>,
    inbox: Sender<Message>,
    thread: Option<JoinHandle<()>>,
    /// Read once at the start; later changes go to the database only.
    settings: HashMap<String, String>,
}

impl LocalLibrary {
    /// Opens or creates the library in `folder`. What it knew last is there at once; then it looks
    /// for changes in the background.
    pub fn open(folder: &Path) -> Result<Self, Error> {
        fs::create_dir_all(folder)?;
        let mut store = Store::open(&folder.join(DATABASE))?;
        let settings = store.settings()?;
        let shared = Arc::new(Shared::default());
        shared.publish(Index::load(&mut store)?);
        let folders = store.folders()?;
        shared.tell(|status| {
            // The scan finds out the truth. Asking a sleeping network disk here would hold up the start.
            status.folders = folders.into_iter().map(|f| MusicFolder { available: true, path: f.path }).collect();
        });
        let (inbox, messages) = channel();
        let worker = Worker::new(store, shared.clone());
        let thread = std::thread::Builder::new().name("melofy-library".into()).spawn(move || worker.run(&messages))?;
        Ok(Self { shared, inbox, thread: Some(thread), settings })
    }

    fn post(&self, message: Message) {
        self.shared.waiting.fetch_add(1, Ordering::AcqRel);
        // Fails only if the thread is gone; then nothing can be kept any more.
        let _ = self.inbox.send(message);
    }
}

impl SettingStorage for LocalLibrary {
    fn load(&self, name: &str) -> Option<String> {
        self.settings.get(name).cloned()
    }

    fn save(&self, name: &'static str, value: String) {
        self.post(Message::Setting(name, value));
    }
}

impl Drop for LocalLibrary {
    fn drop(&mut self) {
        self.post(Message::Quit);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Library for LocalLibrary {
    fn albums(&self, filter: &str, sort: Sort) -> Arc<[AlbumId]> {
        self.shared.index().list_albums(filter, sort)
    }

    fn songs(&self, filter: &str, sort: Sort) -> Arc<[SongId]> {
        self.shared.index().list_songs(filter, sort)
    }

    fn artists(&self, filter: &str) -> Arc<[ArtistId]> {
        self.shared.index().list_artists(filter)
    }

    /// Playlists come with Phase 4 of the roadmap.
    fn playlists(&self, _: &str) -> Arc<[PlaylistId]> {
        Arc::from([])
    }

    fn album(&self, id: AlbumId) -> Option<Album> {
        self.shared.index().album(id).map(|entry| entry.album.clone())
    }

    fn song(&self, id: SongId) -> Option<Song> {
        self.shared.index().song(id).cloned()
    }

    fn artist(&self, id: ArtistId) -> Option<Artist> {
        self.shared.index().artist(id).cloned()
    }

    fn playlist(&self, _: PlaylistId) -> Option<Playlist> {
        None
    }

    fn album_songs(&self, id: AlbumId) -> Arc<[SongId]> {
        self.shared.index().album(id).map_or_else(|| Arc::from([]), |entry| entry.songs.clone())
    }

    fn playlist_songs(&self, _: PlaylistId) -> Arc<[SongId]> {
        Arc::from([])
    }

    fn artist_albums(&self, id: ArtistId) -> Arc<[AlbumId]> {
        self.shared.index().artist_albums(id)
    }

    fn cover(&self, id: AlbumId, side: u32) -> Option<Cover> {
        album_picture(&self.shared.index(), id).map(|picture| picture::cover(&picture, side))
    }

    /// An `.lrc` file with the same name next to the song, else the lyrics inside it.
    fn lyrics(&self, id: SongId) -> Option<Arc<Lyrics>> {
        let index = self.shared.index();
        let file = index.file(id)?;
        let beside = || {
            let path = file.with_extension("lrc");
            let small = fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() <= MAX_LYRICS);
            small.then(|| fs::read(path).ok()).flatten().map(|bytes| text::decode(&bytes))
        };
        let read = |text: String| lyrics::parse(text.as_bytes());
        beside().and_then(read).or_else(|| tags::lyrics(file).and_then(read)).map(Arc::new)
    }

    fn file(&self, id: SongId) -> Option<PathBuf> {
        self.shared.index().file(id).map(Path::to_path_buf)
    }

    fn status(&self) -> Option<LibraryStatus> {
        Some(self.shared.status.lock().unwrap_or_else(PoisonError::into_inner).clone())
    }

    fn manage(&self, command: LibraryCommand) {
        self.post(Message::Command(command));
    }

    fn on_change(&self, notify: Listener) {
        self.shared.listeners.lock().unwrap_or_else(PoisonError::into_inner).push(notify);
    }
}

fn album_picture(index: &Index, id: AlbumId) -> Option<image::DynamicImage> {
    let songs = &index.album(id)?.songs;
    songs.iter().take(PICTURE_SONGS).filter_map(|song| index.file(*song)).find_map(picture::find)
}
