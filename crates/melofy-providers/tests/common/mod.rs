//! Helpers for the tests. Everything is generated here; no real music and no real server.
#![allow(dead_code)] // Each test program uses a different part.

pub mod server;

use std::fs;
use std::io::{self, ErrorKind, Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use melofy_net::{Address, HttpClient, HttpSource, SourceOptions};
use melofy_provider_api::{HttpAddress, HttpMedia, MediaHandle, MediaLocation};

/// A folder of its own that disappears at the end of the test.
pub struct TempFolder(pub PathBuf);

impl TempFolder {
    pub fn new() -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("melofy-{}-{number}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        path
    }
}

impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn chunk(name: &[u8; 4], content: &[u8]) -> Vec<u8> {
    let mut bytes = name.to_vec();
    bytes.extend((content.len() as u32).to_le_bytes());
    bytes.extend(content);
    if content.len() % 2 == 1 {
        bytes.push(0);
    }
    bytes
}

/// A quiet tone, mono, 8 kHz, 16 bit, followed by an extra chunk if there is one.
pub fn wav(milliseconds: u32, extra: &[u8]) -> Vec<u8> {
    let format = [1, 0, 1, 0, 0x40, 0x1F, 0, 0, 0x80, 0x3E, 0, 0, 2, 0, 16, 0];
    let samples: Vec<u8> = (0..milliseconds * 8)
        .flat_map(|n| (((f64::from(n) * 0.3).sin() * 1000.0) as i16).to_le_bytes())
        .collect();
    let mut content = b"WAVE".to_vec();
    content.extend(chunk(b"fmt ", &format));
    content.extend(chunk(b"data", &samples));
    content.extend(extra);
    chunk(b"RIFF", &content)
}

/// An ID3 tag inside a WAV file: title, artist, album, track number and perhaps a front cover.
pub fn id3(title: &str, artist: &str, album: &str, track: &str, cover: Option<&[u8]>) -> Vec<u8> {
    fn frame(name: &[u8; 4], content: &[u8]) -> Vec<u8> {
        let mut bytes = name.to_vec();
        bytes.extend((content.len() as u32).to_be_bytes());
        bytes.extend([0, 0]);
        bytes.extend(content);
        bytes
    }
    let mut frames = Vec::new();
    for (name, value) in [(b"TIT2", title), (b"TPE1", artist), (b"TALB", album), (b"TRCK", track)] {
        frames.extend(frame(name, &[&[0], value.as_bytes()].concat()));
    }
    if let Some(cover) = cover {
        frames.extend(frame(b"APIC", &[b"\0image/png\0\x03\0", cover].concat()));
    }
    let size = frames.len() as u32;
    let mut tag = b"ID3\x03\0\0".to_vec();
    tag.extend([21, 14, 7, 0].map(|shift| (size >> shift & 0x7F) as u8));
    tag.extend(frames);
    chunk(b"id3 ", &tag)
}

/// Starts like a PNG file. Nobody decodes it here.
pub fn png(length: usize) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.resize(length, 7);
    bytes
}

/// Bytes in which every position is recognisable, so that a shift by one is noticed.
pub fn noise(length: usize) -> Vec<u8> {
    let mut state = 0x2545_F491_u32;
    let next = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state as u8
    };
    std::iter::repeat_with(next).take(length).collect()
}

/// Small pieces and little patience, so that the tests are fast.
pub const QUICK: SourceOptions =
    SourceOptions { piece: 64 * 1024, ahead: 3, patience: Duration::from_millis(600) };

pub trait Song: Read + Seek + Send {}
impl<T: Read + Seek + Send> Song for T {}

/// What the core does with a handle.
pub fn open_handle(handle: MediaHandle) -> io::Result<Box<dyn Song>> {
    fn address(from: HttpAddress) -> Address {
        Address { url: from.url, headers: from.headers, expires: from.expires }
    }
    match handle.location {
        MediaLocation::File(path) => Ok(Box::new(fs::File::open(path)?)),
        MediaLocation::Http(HttpMedia { address: first, renew }) => {
            let renew = renew.map(|renew| {
                Arc::new(move || renew().map(address).map_err(io::Error::from)) as melofy_net::Renew
            });
            let client = HttpClient::new();
            let source =
                HttpSource::open(&client, address(first), renew, QUICK, Arc::new(|| false))?;
            Ok(Box::new(source))
        }
        MediaLocation::Live(_) => Err(ErrorKind::Unsupported.into()),
    }
}

/// Reads to the end and repeats temporary failures, as the engine does.
pub fn read_patiently(source: &mut dyn Read) -> io::Result<Vec<u8>> {
    let started = Instant::now();
    let mut bytes = Vec::new();
    let mut buffer = vec![0; 10_007];
    loop {
        match source.read(&mut buffer) {
            Ok(0) => return Ok(bytes),
            Ok(count) => bytes.extend(&buffer[..count]),
            Err(e) if is_temporary(&e) && started.elapsed() < Duration::from_secs(10) => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => return Err(e),
        }
    }
}

pub fn is_temporary(error: &io::Error) -> bool {
    use ErrorKind::{ConnectionReset, NotConnected, TimedOut};
    matches!(error.kind(), ConnectionReset | NotConnected | TimedOut)
}

/// Windows allows junctions without administrator rights, unlike symbolic links.
pub fn junction(link: &Path, target: &Path) -> bool {
    // `mklink` takes forward slashes for options.
    let path = |path: &Path| path.to_str().unwrap().replace('/', "\\");
    std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .args([path(link), path(target)])
        .output()
        .is_ok_and(|output| output.status.success())
}
