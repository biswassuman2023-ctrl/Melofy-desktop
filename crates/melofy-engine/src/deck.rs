//! One song on its own worker thread.
//!
//! The worker opens, decodes and waits; the control thread only looks at what is ready. Therefore a
//! source that never answers cannot delay a command. Such a worker is abandoned: it is told to
//! stop, and ends as soon as its source returns.

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, Thread};
use std::time::Duration;

use crate::decode::{Decoder, Info, Step};
use crate::engine::Track;
use crate::loudness;
use crate::source::{Cancel, Loudness, Patient, Reason, with_retry};

/// Decoded audio held per deck, in seconds. Enough to refill the ring twice while a source
/// recovers, and only 192 KB at 48 kHz.
const AHEAD_SECONDS: f32 = 0.5;
/// Blocks are cut to about 20 ms, so that commands are noticed quickly.
const BLOCK_FRAMES: usize = 1024;
/// Unusable packets in a row before a song is given up: about 5 s of MP3.
const MAX_BAD_PACKETS: u32 = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeckState {
    Opening,
    Decoding,
    /// Everything is decoded; blocks may still be waiting.
    Ended,
    Failed(Reason),
}

/// A seek. The number tells two seeks to the same frame apart.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Target {
    number: u32,
    frame: u64,
}

struct Inner {
    state: DeckState,
    info: Option<Info>,
    blocks: VecDeque<Vec<f32>>,
    frames: usize,
    /// Target of a seek that the worker has not finished yet.
    seek: Option<Target>,
    seeks: u32,
    /// Song frame of the first sample in `blocks`.
    first: u64,
    bad_packets: u32,
    loudness: Loudness,
    /// Somebody listens already.
    measuring: bool,
    closed: bool,
}

impl Inner {
    fn begin_seek(&mut self, frame: u64) {
        self.blocks.clear();
        self.frames = 0;
        self.seeks = self.seeks.wrapping_add(1);
        self.seek = Some(Target { number: self.seeks, frame });
        if self.state == DeckState::Ended {
            self.state = DeckState::Decoding;
        }
    }
}

struct Shared {
    inner: Mutex<Inner>,
    changed: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Handle of the control thread. Dropping it abandons the worker.
pub struct Deck {
    pub track: Track,
    shared: Arc<Shared>,
    cancel: Cancel,
}

pub enum Pull {
    Audio(Vec<f32>),
    /// Nothing ready yet.
    Wait,
    End,
}

impl Deck {
    /// `start` is the first frame wanted, as a time, because the rate is not known yet.
    pub fn open(track: Track, start: Duration, patience: Duration, control: Thread) -> Self {
        let shared = Arc::new(Shared {
            inner: Mutex::new(Inner {
                state: DeckState::Opening,
                info: None,
                blocks: VecDeque::new(),
                frames: 0,
                seek: None,
                seeks: 0,
                first: 0,
                bad_packets: 0,
                loudness: Loudness::Unknown,
                measuring: false,
                closed: false,
            }),
            changed: Condvar::new(),
        });
        let cancel = Cancel::default();
        let worker = Worker { track: track.clone(), shared: shared.clone(), cancel: cancel.clone(), patience, control };
        let spawned = thread::Builder::new().name("melofy-deck".into()).spawn(move || {
            // Decoders read untrusted data. A panic there must end one song, not the player.
            let result = catch_unwind(AssertUnwindSafe(|| worker.run(start)));
            let reason = match result {
                Ok(Ok(())) => return,
                Ok(Err(reason)) => reason,
                Err(_) => Reason::Internal,
            };
            worker.shared.lock().state = DeckState::Failed(reason);
            worker.control.unpark();
        });
        if spawned.is_err() {
            shared.lock().state = DeckState::Failed(Reason::Internal);
        }
        Self { track, shared, cancel }
    }

    pub fn state(&self) -> DeckState {
        self.shared.lock().state
    }

    pub fn info(&self) -> Option<Info> {
        self.shared.lock().info
    }

    /// Song frame of the next sample from [`pull`](Self::pull).
    pub fn next_frame(&self) -> u64 {
        let inner = self.shared.lock();
        inner.seek.map_or(inner.first, |t| t.frame)
    }

    pub fn bad_packets(&self) -> u32 {
        self.shared.lock().bad_packets
    }

    /// Decibels that bring this song to the usual loudness, once they are known. The first question
    /// may start listening to the song, on a thread of its own.
    pub fn gain(&self) -> Option<f32> {
        let mut inner = self.shared.lock();
        match inner.loudness {
            Loudness::Gain(gain) => return Some(loudness::limited(gain)),
            Loudness::Measure if !inner.measuring => inner.measuring = true,
            _ => return None,
        }
        drop(inner);
        let (track, shared, cancel) = (self.track.clone(), self.shared.clone(), self.cancel.clone());
        let listen = move || {
            let found = catch_unwind(AssertUnwindSafe(|| {
                let inner = (track.open)(&cancel).ok()?;
                let budget = Duration::from_secs(5);
                loudness::listen(&mut Decoder::open(Patient { inner, budget, cancel: cancel.clone() }).ok()?)
            }));
            let gain = found.ok().flatten().map(loudness::gain);
            shared.lock().loudness = gain.map_or(Loudness::Unknown, Loudness::Gain);
        };
        // Without a thread the song keeps its own loudness.
        let _ = thread::Builder::new().name("melofy-listen".into()).spawn(listen);
        None
    }

    pub fn is_ready(&self) -> bool {
        let inner = self.shared.lock();
        inner.info.is_some() && inner.seek.is_none() && (!inner.blocks.is_empty() || inner.state == DeckState::Ended)
    }

    pub fn pull(&self) -> Pull {
        let mut inner = self.shared.lock();
        if inner.seek.is_some() {
            return Pull::Wait;
        }
        match inner.blocks.pop_front() {
            Some(block) => {
                let frames = block.len() / 2;
                inner.frames -= frames;
                inner.first += frames as u64;
                drop(inner);
                self.shared.changed.notify_one();
                Pull::Audio(block)
            }
            None => match inner.state {
                DeckState::Ended | DeckState::Failed(_) => Pull::End,
                _ => Pull::Wait,
            },
        }
    }

    /// Drops everything decoded so far and continues at `frame`.
    pub fn seek(&self, frame: u64) {
        self.shared.lock().begin_seek(frame);
        self.shared.changed.notify_one();
    }
}

impl Drop for Deck {
    fn drop(&mut self) {
        self.cancel.cancel();
        self.shared.lock().closed = true;
        self.shared.changed.notify_one();
    }
}

struct Worker {
    track: Track,
    shared: Arc<Shared>,
    cancel: Cancel,
    patience: Duration,
    control: Thread,
}

impl Worker {
    fn open(&self) -> Result<Decoder, Reason> {
        let inner = with_retry(self.patience, &self.cancel, || (self.track.open)(&self.cancel))
            .map_err(|e| crate::source::reason_of(&e))?;
        self.shared.lock().loudness = inner.loudness();
        Decoder::open(Patient { inner, budget: self.patience, cancel: self.cancel.clone() })
    }

    fn run(&self, start: Duration) -> Result<(), Reason> {
        let mut decoder = self.open()?;
        let info = decoder.info();
        let first = (start.as_secs_f64() * f64::from(info.rate)).round() as u64;
        {
            let mut inner = self.shared.lock();
            inner.info = Some(info);
            inner.state = DeckState::Decoding;
            if first > 0 && inner.seek.is_none() {
                inner.begin_seek(first);
            }
        }
        self.control.unpark();

        let ahead = (AHEAD_SECONDS * info.rate as f32) as usize;
        let mut pending: Vec<f32> = Vec::new();
        let mut bad_in_a_row = 0;
        let mut ended = false;
        loop {
            // Wait for room or for something to do.
            let seek = {
                let mut inner = self.shared.lock();
                while !inner.closed && inner.seek.is_none() && (ended || inner.frames >= ahead) {
                    inner = self.shared.changed.wait(inner).unwrap_or_else(PoisonError::into_inner);
                }
                if inner.closed {
                    return Ok(());
                }
                inner.seek
            };
            if let Some(target) = seek {
                pending.clear();
                ended = false;
                bad_in_a_row = 0;
                self.move_to(&mut decoder, target)?;
                let mut inner = self.shared.lock();
                if inner.seek == Some(target) {
                    inner.seek = None;
                    inner.first = target.frame;
                }
                drop(inner);
                self.control.unpark();
                continue;
            }

            match decoder.step(&mut pending)? {
                Step::Audio => bad_in_a_row = 0,
                Step::Patched => {
                    bad_in_a_row = 0;
                    self.shared.lock().bad_packets += 1;
                }
                Step::Skipped => {
                    bad_in_a_row += 1;
                    self.shared.lock().bad_packets += 1;
                    if bad_in_a_row > MAX_BAD_PACKETS {
                        return Err(Reason::Damaged);
                    }
                }
                Step::End => {
                    if decoder.position() == 0 {
                        return Err(Reason::Empty);
                    }
                    ended = true;
                }
            }
            if ended || pending.len() >= BLOCK_FRAMES * 2 {
                self.publish(&mut pending, ended);
            }
        }
    }

    fn publish(&self, pending: &mut Vec<f32>, ended: bool) {
        let mut inner = self.shared.lock();
        if inner.seek.is_none() {
            if !pending.is_empty() {
                inner.frames += pending.len() / 2;
                inner.blocks.push_back(std::mem::take(pending));
            }
            if ended {
                inner.state = DeckState::Ended;
            }
        }
        drop(inner);
        self.control.unpark();
    }

    /// Seeks, or opens the source again and decodes up to the target where that is impossible.
    fn move_to(&self, decoder: &mut Decoder, target: Target) -> Result<(), Reason> {
        let frame = target.frame;
        if decoder.info().seekable && decoder.seek(frame).is_ok() {
            return Ok(());
        }
        if decoder.position() > frame || decoder.info().seekable {
            *decoder = self.open()?;
        }
        let mut sink = Vec::new();
        while decoder.position() < frame {
            if self.shared.lock().closed {
                return Ok(());
            }
            sink.clear();
            match decoder.step(&mut sink)? {
                Step::End => return Ok(()),
                Step::Audio | Step::Patched | Step::Skipped => {}
            }
            // The step that crosses the target returns samples after it, which must not be lost.
            let after = decoder.position();
            if after > frame {
                let keep = ((after - frame) * 2) as usize;
                let mut inner = self.shared.lock();
                if inner.seek == Some(target) {
                    let tail = sink.split_off(sink.len() - keep.min(sink.len()));
                    inner.frames += tail.len() / 2;
                    inner.blocks.push_back(tail);
                }
            }
        }
        Ok(())
    }
}
