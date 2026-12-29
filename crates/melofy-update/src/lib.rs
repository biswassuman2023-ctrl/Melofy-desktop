//! New versions of Melofy: looks for them, checks that they come from the owner of the key, and starts
//! their installer. No thread runs in between.

mod offer;

use std::fs;
use std::io::BufWriter;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread;
use std::time::Duration;

use melofy_api::{Problem, UpdateStage, UpdateState, Updates};
use melofy_net::{Address, HttpClient, NetError};
use sha2::{Digest, Sha256};

pub use offer::{MOST_BYTES, Offer, Version, hex};

/// The page of the newest release. The files of the release lie below `/download/`.
pub const RELEASE: &str = "https://github.com/biswassuman2023-ctrl/Melofy-desktop/releases/latest";
const OFFER: &str = "update.json";
/// Fits the offer many times.
const MOST_OFFER: usize = 16 * 1024;
const FOLDER: &str = "update";
const PATIENCE: Duration = Duration::from_secs(60);

/// The public half of the key. The other half is with the owner and not in this repository.
fn key() -> [u8; 64] {
    hex(include_str!("key.pub")).unwrap_or([0; 64])
}

pub struct Updater {
    inner: Arc<Inner>,
}

struct Inner {
    client: HttpClient,
    /// Folder of the release on the server, without a slash at the end.
    place: String,
    /// Melofy's own data.
    data: PathBuf,
    key: [u8; 64],
    now: Mutex<Now>,
    told: OnceLock<Box<dyn Fn() + Send + Sync>>,
}

#[derive(Default)]
struct Now {
    state: UpdateState,
    offer: Option<Offer>,
}

fn problem(error: NetError) -> Problem {
    match error {
        NetError::Offline | NetError::TimedOut => Problem::Offline,
        NetError::Busy { .. } => Problem::Busy,
        NetError::Status(404) => Problem::NotFound,
        _ => Problem::Unsupported,
    }
}

impl Updater {
    /// `place` replaces the server for a test. What it offers needs the same signature.
    pub fn new(client: HttpClient, data: &Path, place: Option<String>, installed: bool) -> Self {
        Self::with_key(client, data, place, installed, key())
    }

    #[doc(hidden)]
    pub fn with_key(client: HttpClient, data: &Path, place: Option<String>, installed: bool, key: [u8; 64]) -> Self {
        let place = place.unwrap_or_else(|| format!("{RELEASE}/download"));
        let now = Now { state: UpdateState { installed, ..UpdateState::default() }, offer: None };
        let inner = Inner {
            client,
            place: place.trim_end_matches('/').into(),
            data: data.into(),
            key,
            now: Mutex::new(now),
            told: OnceLock::new(),
        };
        Self { inner: Arc::new(inner) }
    }

    /// Enters `stage` unless something else is going on, and does the work on a thread of its own.
    fn begin(&self, stage: UpdateStage, work: fn(&Inner)) {
        {
            let mut now = self.inner.now();
            if matches!(now.state.stage, UpdateStage::Looking | UpdateStage::Loading(_) | UpdateStage::Installing) {
                return;
            }
            (now.state.stage, now.state.problem) = (stage, None);
        }
        self.inner.tell();
        let inner = self.inner.clone();
        if thread::Builder::new().name("melofy-update".into()).spawn(move || work(&inner)).is_err() {
            self.inner.set(UpdateStage::Unknown, Some(Problem::Unsupported));
        }
    }
}

impl Inner {
    fn now(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn tell(&self) {
        if let Some(told) = self.told.get() {
            told();
        }
    }

    fn set(&self, stage: UpdateStage, problem: Option<Problem>) {
        {
            let mut now = self.now();
            (now.state.stage, now.state.problem) = (stage, problem);
        }
        self.tell();
    }

    fn look(&self) {
        // What an earlier update has left. Its installer has ended long ago.
        let _ = fs::remove_dir_all(self.data.join(FOLDER));
        let answer = self.client.get(&Address::new(format!("{}/{OFFER}", self.place)), MOST_OFFER);
        let offer = match answer {
            Ok(answer) => Offer::read(&answer.bytes, &self.key).ok_or(Problem::NotPermitted),
            // No release yet, or one without an installer.
            Err(NetError::Status(404)) => return self.set(UpdateStage::Newest, None),
            Err(error) => Err(problem(error)),
        };
        match offer {
            Ok(offer) if offer.version > Version::own() => {
                {
                    let mut now = self.now();
                    now.state.version = offer.version.to_string();
                    now.state.notes = offer.notes.clone();
                    now.offer = Some(offer);
                }
                self.set(UpdateStage::Found, None);
            }
            Ok(_) => self.set(UpdateStage::Newest, None),
            Err(problem) => self.set(UpdateStage::Unknown, Some(problem)),
        }
    }

    fn install(&self) {
        let offer = self.now().offer.clone();
        let Some(offer) = offer else { return self.set(UpdateStage::Unknown, None) };
        let started = self.load(&offer).and_then(|installer| {
            self.set(UpdateStage::Installing, None);
            self.start(&installer)?;
            // By then this Melofy has ended, or the installer could not do it.
            thread::sleep(PATIENCE);
            Err(Problem::Unsupported)
        });
        if let Err::<(), _>(problem) = started {
            self.set(UpdateStage::Found, Some(problem));
        }
    }

    /// The installer, whole and as the signed offer describes it.
    fn load(&self, offer: &Offer) -> Result<PathBuf, Problem> {
        let folder = self.data.join(FOLDER);
        fs::create_dir_all(&folder).map_err(|_| Problem::Unsupported)?;
        let path = folder.join(&offer.file);
        let file = fs::File::create(&path).map_err(|_| Problem::Unsupported)?;
        let mut to = Hashing { file: BufWriter::new(file), hash: Sha256::new() };
        let mut shown = 0;
        let mut arrived = |count: u64| {
            let percent = (count * 100 / offer.size).min(100) as u8;
            if percent != shown {
                shown = percent;
                self.set(UpdateStage::Loading(percent), None);
            }
            true
        };
        let address = Address::new(format!("{}/{}", self.place, offer.file));
        let loaded = self.client.download(&address, offer.size, &mut to, &mut arrived).map_err(problem);
        let Hashing { file, hash } = to;
        let written = file.into_inner().is_ok_and(|file| file.sync_all().is_ok());
        let good = loaded.and_then(|size| match size == offer.size && hash.finalize()[..] == offer.sha256 {
            true if written => Ok(()),
            true => Err(Problem::Unsupported),
            false => Err(Problem::NotPermitted),
        });
        if let Err(problem) = good {
            let _ = fs::remove_file(&path);
            return Err(problem);
        }
        Ok(path)
    }

    /// The installer asks this Melofy to end, and opens the new one.
    fn start(&self, installer: &Path) -> Result<(), Problem> {
        const NO_WINDOW: u32 = 0x0800_0000;
        let mut command = Command::new(installer);
        command.arg("--update").arg("--data").arg(&self.data).creation_flags(NO_WINDOW);
        command.spawn().map(drop).map_err(|_| Problem::Unsupported)
    }
}

struct Hashing {
    file: BufWriter<fs::File>,
    hash: Sha256,
}

impl std::io::Write for Hashing {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let size = self.file.write(bytes)?;
        self.hash.update(&bytes[..size]);
        Ok(size)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.file.flush()
    }
}

impl Updates for Updater {
    fn state(&self) -> UpdateState {
        self.inner.now().state.clone()
    }

    fn look(&self) {
        self.begin(UpdateStage::Looking, Inner::look);
    }

    fn install(&self) {
        let ready = {
            let now = self.inner.now();
            now.state.installed && now.offer.is_some()
        };
        if ready {
            self.begin(UpdateStage::Loading(0), Inner::install);
        }
    }

    fn page(&self) -> String {
        RELEASE.into()
    }

    fn on_change(&self, notify: Box<dyn Fn() + Send + Sync>) {
        let _ = self.inner.told.set(notify);
    }
}
