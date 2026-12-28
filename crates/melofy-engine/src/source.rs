//! What the engine reads from, and why reading can fail.

use std::fs::File;
use std::io::{self, ErrorKind, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use symphonia::core::io::MediaSource;

/// Bytes of one song. The engine never asks where they come from.
///
/// After a failed `read`, a source must be able to continue at the same position, because the
/// engine retries temporary errors.
pub trait Source: Read + Seek + Send + Sync {
    fn byte_len(&self) -> Option<u64>;
    fn is_seekable(&self) -> bool;
    fn loudness(&self) -> Loudness {
        Loudness::Unknown
    }
}

/// What a source knows about how loud its song is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Loudness {
    #[default]
    Unknown,
    /// Decibels that bring the song to the usual loudness.
    Gain(f32),
    /// Reading is quick, so the engine may listen to some places of the song itself.
    Measure,
}

/// A closed list of reasons why a song cannot be played (further).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Reason {
    NotFound,
    AccessDenied,
    /// The source stopped answering and did not come back in time.
    SourceLost,
    Empty,
    /// The content is not a known audio format, whatever the name says.
    NotAudio,
    /// Known, but not playable here: codec, channel count or sample rate.
    Unsupported,
    Damaged,
    /// A decoder failed in a way it should not.
    Internal,
}

/// Tells a source that nobody is interested any more. Sources that wait should look at it.
#[derive(Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// A local file.
pub struct FileSource {
    file: File,
    len: u64,
}

impl FileSource {
    pub fn open(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        let meta = file.metadata()?;
        if !meta.is_file() {
            return Err(ErrorKind::NotFound.into());
        }
        Ok(Self { file, len: meta.len() })
    }
}

impl Read for FileSource {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.file.read(buf)
    }
}

impl Seek for FileSource {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.file.seek(pos)
    }
}

impl Source for FileSource {
    fn byte_len(&self) -> Option<u64> {
        Some(self.len)
    }
    fn is_seekable(&self) -> bool {
        true
    }
    fn loudness(&self) -> Loudness {
        Loudness::Measure
    }
}

/// Errors that may go away when the same read is tried again.
fn is_temporary(kind: ErrorKind) -> bool {
    matches!(
        kind,
        ErrorKind::TimedOut
            | ErrorKind::WouldBlock
            | ErrorKind::ConnectionReset
            | ErrorKind::ConnectionAborted
            | ErrorKind::ConnectionRefused
            | ErrorKind::NotConnected
            | ErrorKind::BrokenPipe
            | ErrorKind::NetworkDown
            | ErrorKind::NetworkUnreachable
            | ErrorKind::HostUnreachable
    )
}

pub(crate) fn reason_of(error: &io::Error) -> Reason {
    match error.kind() {
        ErrorKind::NotFound => Reason::NotFound,
        ErrorKind::PermissionDenied => Reason::AccessDenied,
        ErrorKind::UnexpectedEof | ErrorKind::InvalidData => Reason::Damaged,
        _ => Reason::SourceLost,
    }
}

/// Repeats temporary failures with growing pauses until `budget` is used up or nobody waits.
pub(crate) fn with_retry<T>(
    budget: Duration,
    cancel: &Cancel,
    mut attempt: impl FnMut() -> io::Result<T>,
) -> io::Result<T> {
    let started = Instant::now();
    let mut pause = Duration::from_millis(50);
    loop {
        match attempt() {
            Err(e) if is_temporary(e.kind()) => {
                if cancel.is_cancelled() || started.elapsed() + pause > budget {
                    return Err(e);
                }
                std::thread::sleep(pause);
                pause = (pause * 2).min(Duration::from_secs(1));
            }
            other => return other,
        }
    }
}

/// Adapts a [`Source`] to the decoder library and adds the retries.
pub(crate) struct Patient {
    pub inner: Box<dyn Source>,
    pub budget: Duration,
    pub cancel: Cancel,
}

impl Read for Patient {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancel.is_cancelled() {
            return Err(io::Error::other("cancelled"));
        }
        let inner = &mut self.inner;
        with_retry(self.budget, &self.cancel, || inner.read(buf))
    }
}

impl Seek for Patient {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let inner = &mut self.inner;
        with_retry(self.budget, &self.cancel, || inner.seek(pos))
    }
}

impl MediaSource for Patient {
    fn is_seekable(&self) -> bool {
        self.inner.is_seekable()
    }
    fn byte_len(&self) -> Option<u64> {
        self.inner.byte_len()
    }
}
