//! The library's thread: keeps the database and the disk in agreement.

use std::collections::HashMap;
use std::path::{Path, PathBuf, absolute};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use melofy_api::{LibraryCommand, MusicFolder, ScanProgress};
use melofy_content::color;

use crate::index::Index;
use crate::scan::{self, Found};
use crate::store::{FolderRow, Store};
use crate::{Shared, album_picture, picture};

/// Files read between two entries in the database: some tenths of a second of work, so that a
/// command does not wait long and a crash loses little.
const BATCH: usize = 200;
/// Songs appear while the scan runs, but not so often that building the lists becomes the work.
const SHOW_EVERY: Duration = Duration::from_secs(2);
/// Reading tags waits mostly for the disk. More threads would slow down everything else.
const THREADS: usize = 4;
/// Missing files are remembered for 90 days, so that they return as the same songs.
const REMEMBER: i64 = 90 * 24 * 60 * 60;
/// Progress is shown four times per second at most.
const TELL_EVERY: Duration = Duration::from_millis(250);

pub enum Message {
    Command(LibraryCommand),
    Setting(&'static str, String),
    Quit,
}

pub struct Worker {
    store: Store,
    shared: Arc<Shared>,
    shown: Instant,
    /// How long the last index took.
    cost: Duration,
    told: Instant,
}

/// A command came in, and the scan has to begin again.
struct Interrupted;

type Step<T = ()> = Result<Result<T, Interrupted>, rusqlite::Error>;

impl Worker {
    pub fn new(store: Store, shared: Arc<Shared>) -> Self {
        let now = Instant::now();
        Self { store, shared, shown: now, cost: Duration::ZERO, told: now }
    }

    pub fn run(mut self, messages: &Receiver<Message>) {
        let mut look = true;
        loop {
            let message = if look { messages.try_recv().ok() } else { messages.recv().ok() };
            if let Some(message) = message {
                self.shared.waiting.fetch_sub(1, Ordering::AcqRel);
                match message {
                    Message::Quit => return,
                    Message::Setting(name, value) => report(self.store.set_setting(name, &value)),
                    Message::Command(command) => {
                        report(self.obey(command));
                        look = true;
                    }
                }
            } else if look {
                look = match self.scan() {
                    Ok(Ok(())) => false,
                    Ok(Err(Interrupted)) => true,
                    // A full disk, for example. The next command or start tries again.
                    Err(error) => {
                        report(Err(error));
                        false
                    }
                };
                if !look {
                    self.shared.tell(|status| status.scan = None);
                }
            } else {
                return; // The library was dropped.
            }
        }
    }

    fn obey(&mut self, command: LibraryCommand) -> rusqlite::Result<()> {
        match command {
            LibraryCommand::AddFolder(path) => {
                let Some(path) = absolute(&path).ok().filter(|path| path.is_dir()) else { return Ok(()) };
                let folders = self.store.folders()?;
                if folders.iter().any(|folder| contains(&folder.path, &path)) {
                    return Ok(()); // Its songs are in the library already.
                }
                // The new folder brings the songs of folders inside it.
                for inner in folders.iter().filter(|folder| contains(&path, &folder.path)) {
                    self.store.forget_folder(inner.id)?;
                }
                if let Some(path) = path.to_str() {
                    self.store.add_folder(path)?;
                }
            }
            LibraryCommand::ForgetFolder(path) => {
                for folder in self.store.folders()?.iter().filter(|folder| folder.path == path) {
                    self.store.forget_folder(folder.id)?;
                }
                self.show()?;
            }
            LibraryCommand::Rescan => {}
            // Files on this computer say nothing about it.
            LibraryCommand::HideExplicit(_)
            | LibraryCommand::OnlineLyrics(_)
            | LibraryCommand::Heard(_)
            | LibraryCommand::KeepHistory(_)
            | LibraryCommand::ClearHistory
            | LibraryCommand::UndoHistory
            | LibraryCommand::Transfer(_)
            | LibraryCommand::KeepLooking(_)
            | LibraryCommand::DropMissing
            | LibraryCommand::DeletePlaylist(_)
            | LibraryCommand::UndoPlaylist => return Ok(()),
        }
        self.tell_folders()
    }

    fn tell_folders(&self) -> rusqlite::Result<()> {
        let folders = self.store.folders()?;
        self.shared.tell(|status| {
            status.folders =
                folders.into_iter().map(|f| MusicFolder { available: f.path.is_dir(), path: f.path }).collect();
        });
        Ok(())
    }

    // ---- Scan ----------------------------------------------------------------------------------

    fn scan(&mut self) -> Step {
        let folders = self.store.folders()?;
        if folders.is_empty() {
            return Ok(Ok(()));
        }
        self.shared.tell(|status| status.scan = Some(ScanProgress::default()));
        let mut changed = false;
        for folder in &folders {
            match self.scan_folder(folder)? {
                Ok(any) => changed |= any,
                Err(Interrupted) => {
                    self.show()?;
                    return Ok(Err(Interrupted));
                }
            }
        }
        self.store.change(|change| change.forget_missing(now() - REMEMBER))?;
        if changed {
            self.show()?;
        }
        self.tell_folders()?;
        self.colour_spines()
    }

    /// True if something changed.
    fn scan_folder(&mut self, folder: &FolderRow) -> Step<bool> {
        let shared = self.shared.clone();
        let walk = match scan::walk(&folder.path, || shared.waiting.load(Ordering::Acquire) == 0) {
            Ok(Some(walk)) => walk,
            Ok(None) => return Ok(Err(Interrupted)),
            // Not connected or not readable now. What is known about it stays.
            Err(_) => return Ok(Ok(false)),
        };
        let mut known: HashMap<String, _> =
            self.store.known(folder.id)?.into_iter().map(|known| (known.path.clone(), known)).collect();
        let mut back = Vec::new();
        let new: Vec<&Found> = walk
            .files
            .iter()
            .filter(|found| match known.remove(&found.path) {
                Some(old) if old.size == found.size && old.modified == found.modified => {
                    if old.missing {
                        back.push(old.id);
                    }
                    false
                }
                _ => true,
            })
            .collect();
        // Whatever is still in the table was not found.
        let gone: Vec<u32> = known.values().filter(|old| walk.complete && !old.missing).map(|old| old.id).collect();
        let changed = !(new.is_empty() && gone.is_empty() && back.is_empty());
        self.store.change(|change| {
            gone.iter().try_for_each(|id| change.missing(*id, now()))?;
            back.iter().try_for_each(|id| change.back(*id))
        })?;

        let total = new.len() as u32;
        for (batch, files) in new.chunks(BATCH).enumerate() {
            if self.interrupted() {
                return Ok(Err(Interrupted));
            }
            self.progress((batch * BATCH) as u32, total);
            let songs = scan::read_all(&folder.path, files, THREADS);
            self.store.change(|change| songs.iter().try_for_each(|song| change.write(folder.id, song, now())))?;
            if self.shown.elapsed() > SHOW_EVERY.max(self.cost * 10) {
                self.show()?;
            }
        }
        Ok(Ok(changed))
    }

    /// Takes the colour of each spine from its cover.
    fn colour_spines(&mut self) -> Step {
        let index = self.shared.index();
        let plain: Vec<_> = index.albums().iter().filter(|entry| !entry.has_look).collect();
        let mut waiting = Vec::new();
        for (done, entry) in plain.iter().enumerate() {
            if self.interrupted() {
                self.keep_looks(&mut waiting)?;
                return Ok(Err(Interrupted));
            }
            self.progress(done as u32, plain.len() as u32);
            let id = entry.album.id;
            let (spine, ink) = match album_picture(&index, id) {
                Some(picture) => color::spine(picture::colours(&picture)[0], 5.3),
                None => (entry.album.spine, entry.album.on_spine),
            };
            waiting.push((id.0, entry.modified, spine, ink));
            if self.shown.elapsed() > SHOW_EVERY.max(self.cost * 10) {
                self.keep_looks(&mut waiting)?;
            }
        }
        self.keep_looks(&mut waiting)?;
        Ok(Ok(()))
    }

    fn keep_looks(&mut self, looks: &mut Vec<(u32, i64, melofy_api::Rgb, melofy_api::Rgb)>) -> rusqlite::Result<()> {
        if looks.is_empty() {
            return Ok(());
        }
        self.store
            .change(|change| looks.iter().try_for_each(|(id, of, spine, ink)| change.look(*id, *of, *spine, *ink)))?;
        looks.clear();
        self.show()
    }

    fn interrupted(&self) -> bool {
        self.shared.waiting.load(Ordering::Acquire) > 0
    }

    fn progress(&mut self, done: u32, total: u32) {
        if self.told.elapsed() >= TELL_EVERY {
            self.told = Instant::now();
            self.shared.tell(|status| status.scan = Some(ScanProgress { done, total }));
        }
    }

    fn show(&mut self) -> rusqlite::Result<()> {
        let start = Instant::now();
        let index = Index::load(&mut self.store)?;
        self.shared.publish(index);
        self.cost = start.elapsed();
        self.shown = Instant::now();
        Ok(())
    }
}

/// Windows does not distinguish capital letters in names.
fn contains(outer: &Path, inner: &Path) -> bool {
    let small = |path: &Path| PathBuf::from(path.to_string_lossy().to_lowercase());
    small(inner).starts_with(small(outer))
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs() as i64)
}

/// The text of a database error names tables and codes, never files of the user.
fn report(result: rusqlite::Result<()>) {
    if let Err(error) = result {
        eprintln!("library: {error}");
    }
}
