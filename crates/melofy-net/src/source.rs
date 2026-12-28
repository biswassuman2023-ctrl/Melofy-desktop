//! A song on a server that reads like a file.
//!
//! A thread of its own fetches the song in pieces and stays a little ahead of the reader. Pieces
//! were preferred to one long answer because a server or router that closes an idle connection
//! does no harm, a paused song holds no connection busy, and after a seek or an error only the
//! missing bytes are asked for. The connection is kept open between pieces.

use std::collections::BTreeMap;
use std::fmt;
use std::io::{self, ErrorKind, Read, Seek, SeekFrom};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use crate::client::CONNECT;
use crate::song::Fetcher;
use crate::{Address, HttpClient};

/// Creates a new address for the same song when the old one is no longer accepted.
pub type Renew = Arc<dyn Fn() -> io::Result<Address> + Send + Sync>;
/// True as soon as nobody is interested in the song any more.
pub type Cancelled = Arc<dyn Fn() -> bool + Send + Sync>;

/// How often a waiting reader looks at the cancel check. Below what a person notices.
const CANCEL_POLL: Duration = Duration::from_millis(25);

#[derive(Clone, Copy, Debug)]
pub struct SourceOptions {
    /// Bytes in one request. 256 KB are about 6.5 s of MP3 with 320 kbit/s or 2 s of FLAC with
    /// 1 Mbit/s: few requests, and little is thrown away after a seek.
    pub piece: usize,
    /// Pieces to keep ready after the current one. Four are at least 8 s for the same FLAC, which
    /// covers a short loss of the wireless network, in about 1.5 MB of memory.
    pub ahead: usize,
    /// How long a server may be silent before a read fails with `TimedOut`.
    pub patience: Duration,
}

impl Default for SourceOptions {
    fn default() -> Self {
        Self { piece: 256 * 1024, ahead: 4, patience: Duration::from_secs(8) }
    }
}

/// Bytes of one song over HTTP.
///
/// A failed read does not move the position. Temporary failures (`TimedOut`, `NotConnected`,
/// `ConnectionReset`) can simply be repeated; `NotFound`, `PermissionDenied` and `InvalidData`
/// are final.
pub struct HttpSource {
    shared: Arc<Shared>,
    position: u64,
    len: Option<u64>,
    seekable: bool,
    patience: Duration,
    cancelled: Cancelled,
}

impl HttpSource {
    /// Asks for the beginning of the song and returns as soon as the server has accepted.
    pub fn open(
        client: &HttpClient,
        address: Address,
        renew: Option<Renew>,
        options: SourceOptions,
        cancelled: Cancelled,
    ) -> io::Result<Self> {
        let shared = Arc::new(Shared::new(options));
        let fetcher =
            Fetcher::new(client.clone(), address, renew, options.patience, shared.clone());
        thread::Builder::new().name("melofy-song".into()).spawn(move || fetcher.run())?;
        // From here on, dropping the source also ends the thread.
        let mut source = Self {
            shared,
            position: 0,
            len: None,
            seekable: false,
            patience: options.patience,
            cancelled,
        };
        let (len, seekable) = source.wait(CONNECT + options.patience, |state| state.opened.map(Ok))?;
        source.len = len;
        source.seekable = seekable;
        Ok(source)
    }

    /// `None` if the server does not tell, which only happens without ranges.
    pub fn len(&self) -> Option<u64> {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == Some(0)
    }

    pub fn is_seekable(&self) -> bool {
        self.seekable
    }

    /// Waits until `ready` has an answer, the fetching thread reports a failure, or patience ends.
    fn wait<T>(
        &self,
        patience: Duration,
        mut ready: impl FnMut(&mut State) -> Option<io::Result<T>>,
    ) -> io::Result<T> {
        let started = Instant::now();
        let mut state = self.shared.lock();
        loop {
            if (self.cancelled)() {
                return Err(io::Error::other("cancelled"));
            }
            if let Some(result) = ready(&mut state) {
                return result;
            }
            match state.failure {
                Some(Failure::Final(kind)) => return Err(kind.into()),
                Some(Failure::Temporary(kind)) => {
                    // Reported once; the thread is already trying again.
                    state.failure = None;
                    return Err(kind.into());
                }
                None if started.elapsed() > patience => {
                    return Err(ErrorKind::TimedOut.into());
                }
                None => {}
            }
            state = self.shared.wait(state, CANCEL_POLL);
        }
    }
}

impl Read for HttpSource {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let position = self.position;
        let count = self.wait(self.patience, |state| state.copy(position, buf).map(Ok))?;
        self.position += count as u64;
        self.shared.move_to(self.position);
        Ok(count)
    }
}

impl Seek for HttpSource {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let target = match to {
            SeekFrom::Start(position) => Some(position),
            SeekFrom::Current(offset) => self.position.checked_add_signed(offset),
            SeekFrom::End(offset) => {
                self.len.ok_or(ErrorKind::Unsupported)?.checked_add_signed(offset)
            }
        }
        .ok_or(ErrorKind::InvalidInput)?;
        if target != self.position {
            if !self.seekable {
                return Err(ErrorKind::Unsupported.into());
            }
            self.position = target;
            self.shared.move_to(target);
        }
        Ok(target)
    }
}

impl Drop for HttpSource {
    fn drop(&mut self) {
        // Not waited for: the thread may be inside a request, which ends by its own time limits.
        self.shared.update(|state| state.closed = true);
    }
}

impl fmt::Debug for HttpSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "HttpSource(at {} of {:?})", self.position, self.len)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Failure {
    Temporary(ErrorKind),
    Final(ErrorKind),
}

/// What the reader and the fetching thread share.
pub(crate) struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

pub(crate) struct State {
    /// Start of each piece, divided by the piece size, and the bytes that have arrived so far.
    pieces: BTreeMap<u64, Vec<u8>>,
    piece: u64,
    ahead: u64,
    /// Where the reader is.
    position: u64,
    /// Length and whether ranges work, once the server has answered.
    pub opened: Option<(Option<u64>, bool)>,
    /// Where the song ends. Without a declared length it is known only when the end is reached.
    pub end: Option<u64>,
    pub failure: Option<Failure>,
    pub closed: bool,
}

impl Shared {
    fn new(options: SourceOptions) -> Self {
        let state = State {
            pieces: BTreeMap::new(),
            piece: options.piece.clamp(1024, 16 * 1024 * 1024) as u64,
            ahead: options.ahead.min(1024) as u64,
            position: 0,
            opened: None,
            end: None,
            failure: None,
            closed: false,
        };
        Self { state: Mutex::new(state), changed: Condvar::new() }
    }

    pub fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn wait<'a>(&self, state: MutexGuard<'a, State>, time: Duration) -> MutexGuard<'a, State> {
        self.changed.wait_timeout(state, time).unwrap_or_else(PoisonError::into_inner).0
    }

    pub fn update<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        let result = change(&mut self.lock());
        self.changed.notify_all();
        result
    }

    fn move_to(&self, position: u64) {
        let mut state = self.lock();
        let before = state.position / state.piece;
        state.position = position;
        let current = position / state.piece;
        if current != before {
            // One piece behind stays, because decoders like to look back a little.
            let keep = current.saturating_sub(1)..=current + state.ahead;
            state.pieces.retain(|index, _| keep.contains(index));
            self.changed.notify_all();
        }
    }
}

impl State {
    /// Copies what is there at `position`; `Some(0)` at the end of the song.
    fn copy(&self, position: u64, buf: &mut [u8]) -> Option<usize> {
        if self.end.is_some_and(|end| position >= end) {
            return Some(0);
        }
        let piece = self.pieces.get(&(position / self.piece))?;
        let available = piece.get((position % self.piece) as usize..)?;
        let count = available.len().min(buf.len());
        buf[..count].copy_from_slice(&available[..count]);
        (count > 0).then_some(count)
    }

    /// The first byte that is missing in the current piece or the following ones, and the end of
    /// the piece that it belongs to.
    pub fn wanted(&self) -> Option<(u64, u64)> {
        let current = self.position / self.piece;
        for index in current..=current + self.ahead {
            let start = index.checked_mul(self.piece)?;
            let stop = start.checked_add(self.piece)?.min(self.end.unwrap_or(u64::MAX));
            let from = start + self.pieces.get(&index).map_or(0, |p| p.len() as u64);
            if start >= stop {
                return None;
            }
            if from < stop {
                return Some((from, stop));
            }
        }
        None
    }

    /// Adds bytes that belong exactly at `from`, which must come from [`State::wanted`].
    pub fn append(&mut self, from: u64, bytes: &[u8]) {
        self.pieces.entry(from / self.piece).or_default().extend_from_slice(bytes);
        self.failure = None;
    }
}
