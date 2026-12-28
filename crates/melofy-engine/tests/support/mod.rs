//! Shared parts of the engine tests: signals, sources and a small test bench.
#![allow(dead_code)]

use std::io::{self, Cursor, Read, Seek, SeekFrom};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use melofy_engine::*;

/// Noise in which every frame is different, so that a wrong position is always noticed.
pub fn noise(seed: u64, frames: usize) -> Vec<[i16; 2]> {
    (0..frames as u64)
        .map(|i| {
            let mut x = (i ^ (seed << 40)).wrapping_add(0x9E37_79B9_7F4A_7C15);
            x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            x ^= x >> 31;
            // Never zero, so that inserted silence is recognised.
            [(x as i16) | 1, ((x >> 16) as i16) | 1]
        })
        .collect()
}

/// Two gliding tones, different on both sides. Smooth, so that clicks can be measured.
pub fn tones(rate: u32, frames: usize) -> Vec<[i16; 2]> {
    (0..frames)
        .map(|i| {
            let t = i as f64 / f64::from(rate);
            let a = (std::f64::consts::TAU * (330.0 * t + 11.0 * t * t)).sin();
            let b = (std::f64::consts::TAU * (523.7 * t - 7.0 * t * t)).sin();
            [((a * 0.6 + b * 0.2) * 32767.0) as i16, ((b * 0.6 - a * 0.2) * 32767.0) as i16]
        })
        .collect()
}

pub fn wav(rate: u32, frames: &[[i16; 2]]) -> Arc<Vec<u8>> {
    let data = frames.len() as u32 * 4;
    let mut v = Vec::with_capacity(44 + data as usize);
    v.extend(b"RIFF");
    v.extend((36 + data).to_le_bytes());
    v.extend(b"WAVEfmt ");
    v.extend(16u32.to_le_bytes());
    v.extend(1u16.to_le_bytes());
    v.extend(2u16.to_le_bytes());
    v.extend(rate.to_le_bytes());
    v.extend((rate * 4).to_le_bytes());
    v.extend(4u16.to_le_bytes());
    v.extend(16u16.to_le_bytes());
    v.extend(b"data");
    v.extend(data.to_le_bytes());
    for [l, r] in frames {
        v.extend(l.to_le_bytes());
        v.extend(r.to_le_bytes());
    }
    Arc::new(v)
}

pub fn floats(frames: &[[i16; 2]]) -> Vec<f32> {
    frames.iter().flatten().map(|&s| f32::from(s) / 32768.0).collect()
}

#[derive(Clone)]
pub struct Bytes(pub Arc<Vec<u8>>);
impl AsRef<[u8]> for Bytes {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

/// What a source does wrong, looked at before every read.
pub type Trouble = Arc<dyn Fn(u64) -> io::Result<()> + Send + Sync>;

pub struct TestSource {
    data: Cursor<Bytes>,
    trouble: Option<Trouble>,
    seekable: bool,
}

impl Read for TestSource {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if let Some(t) = &self.trouble {
            t(self.data.position())?;
        }
        self.data.read(buf)
    }
}
impl Seek for TestSource {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        if !self.seekable {
            return Err(io::ErrorKind::Unsupported.into());
        }
        self.data.seek(pos)
    }
}
impl Source for TestSource {
    fn byte_len(&self) -> Option<u64> {
        Some(self.data.get_ref().0.len() as u64)
    }
    fn is_seekable(&self) -> bool {
        self.seekable
    }
}

pub fn track(ticket: u64, data: &Arc<Vec<u8>>) -> Track {
    troubled(ticket, data, None, true)
}

pub fn troubled(ticket: u64, data: &Arc<Vec<u8>>, trouble: Option<Trouble>, seekable: bool) -> Track {
    let data = Bytes(data.clone());
    Track::new(ticket, move |_| {
        Ok(Box::new(TestSource {
            data: Cursor::new(data.clone()),
            trouble: trouble.clone(),
            seekable,
        }))
    })
}

/// An engine with a memory output, and its events.
pub struct Bench {
    pub engine: Engine,
    pub probe: MemoryProbe,
    inbox: Receiver<Event>,
    pub events: Mutex<Vec<Event>>,
}

impl Bench {
    pub fn new(rate: u32) -> Self {
        Self::with(rate, Config { patience: Duration::from_secs(2), ..Config::default() })
    }

    pub fn with(rate: u32, config: Config) -> Self {
        let (output, probe) = MemoryOutput::new(rate);
        let (tx, inbox) = channel();
        let engine = Engine::new(Box::new(output), config, move |e| {
            let _ = tx.send(e);
        })
        .unwrap();
        Self { engine, probe, inbox, events: Mutex::default() }
    }

    pub fn start(&self, track: Track) {
        self.engine.play();
        self.engine.load(track, Duration::ZERO);
        self.engine.sync();
    }

    /// Sets the next song and waits until it is ready, because a loaded computer may otherwise reach
    /// the end of the current song first.
    pub fn prepare(&self, track: Track) {
        let wanted = track.ticket;
        self.engine.set_next(Some(track));
        self.wait_for(|e| *e == Event::Prepared { ticket: wanted });
    }

    pub fn pull(&self, frames: usize) -> Vec<f32> {
        self.probe.pull(frames)
    }

    /// Everything until the end of the last song, without the silence after it.
    pub fn pull_to_end(&self) -> Vec<f32> {
        let mut out = Vec::new();
        while !self.saw(|e| *e == Event::Ended) {
            out.extend(self.pull(441));
            assert!(out.len() < 2 * 48_000 * 600, "no end after ten minutes of audio");
        }
        while out.last() == Some(&0.0) {
            out.pop();
        }
        if out.len() % 2 == 1 {
            out.push(0.0);
        }
        out
    }

    pub fn all_events(&self) -> Vec<Event> {
        let mut events = self.events.lock().unwrap();
        events.extend(self.inbox.try_iter());
        events.clone()
    }

    pub fn saw(&self, test: impl Fn(&Event) -> bool) -> bool {
        self.all_events().iter().any(test)
    }

    pub fn wait_for(&self, test: impl Fn(&Event) -> bool) -> Duration {
        let started = Instant::now();
        while !self.saw(&test) {
            assert!(started.elapsed() < Duration::from_secs(10), "missing event: {:?}", self.all_events());
            std::thread::sleep(Duration::from_millis(1));
        }
        started.elapsed()
    }

    pub fn started(&self) -> Vec<u64> {
        let events = self.all_events();
        events.iter().filter_map(|e| if let Event::Started { ticket, .. } = e { Some(*ticket) } else { None }).collect()
    }
}

/// Where `piece` is found in `whole`, in frames, exactly.
pub fn find(whole: &[f32], piece: &[f32]) -> Option<usize> {
    let first = &piece[..2.min(piece.len())];
    (0..=(whole.len().checked_sub(piece.len())?) / 2)
        .find(|&i| &whole[i * 2..i * 2 + 2] == first && whole[i * 2..i * 2 + piece.len()] == *piece)
}

pub fn largest_difference(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
}

pub fn ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}
