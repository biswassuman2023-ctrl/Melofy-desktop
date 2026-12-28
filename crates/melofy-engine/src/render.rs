//! The body of the device callback.
//!
//! Everything here runs on the audio thread of the system, which must never wait. The rules: no
//! allocation, no lock, no input or output. The renderer only reads atomics and two wait-free
//! single-producer rings.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::*};
use std::thread::Thread;
use std::time::Instant;

use rtrb::Consumer;

/// The engine works in stereo throughout.
pub const STEREO: usize = 2;
/// Pause, resume and volume. 10 ms is short enough to feel immediate and long enough not to click.
const LEVEL_SECONDS: f32 = 0.010;
/// The dip around a seek or skip, in each direction.
const DIP_SECONDS: f32 = 0.005;
const MAX_CUTS: usize = 16;

/// Leave out the frames from `from` up to `to`. The samples on both sides belong together.
#[derive(Clone, Copy, Debug)]
pub struct Cut {
    pub from: u64,
    pub to: u64,
}

/// What the control thread and the renderer tell each other. Positions are ring frames: the number
/// of stereo frames that were written before, counted from the start of the engine.
pub struct Shared {
    pub playing: AtomicBool,
    volume: AtomicU32,
    /// Everything before this frame is obsolete (seek, skip, stop).
    pub jump_to: AtomicU64,
    /// No audio will follow after this frame. `u64::MAX` while more is expected.
    pub finish: AtomicU64,

    /// Where the last song that follows silence begins, if it begins at its first sample.
    pub song_start: AtomicU64,

    /// Written by the renderer from here on.
    pub read: AtomicU64,
    pub holding: AtomicBool,
    pub starved: AtomicU32,
    callback_at: AtomicU64,
    callback_frame: AtomicU64,
    /// Frames between the callback and the ear, as far as the system knows.
    pub latency: AtomicU32,

    pub epoch: Instant,
    pub control: OnceLock<Thread>,
}

impl Default for Shared {
    fn default() -> Self {
        Self {
            playing: AtomicBool::new(false),
            volume: AtomicU32::new(1.0f32.to_bits()),
            jump_to: AtomicU64::new(0),
            finish: AtomicU64::new(0),
            song_start: AtomicU64::new(u64::MAX),
            read: AtomicU64::new(0),
            holding: AtomicBool::new(true),
            starved: AtomicU32::new(0),
            callback_at: AtomicU64::new(0),
            callback_frame: AtomicU64::new(0),
            latency: AtomicU32::new(0),
            epoch: Instant::now(),
            control: OnceLock::new(),
        }
    }
}

impl Shared {
    pub fn set_volume(&self, volume: f32) {
        let volume = if volume.is_finite() { volume.clamp(0.0, 1.0) } else { 0.0 };
        self.volume.store(volume.to_bits(), Release);
    }

    fn volume(&self) -> f32 {
        f32::from_bits(self.volume.load(Acquire))
    }

    pub fn is_running(&self) -> bool {
        self.playing.load(Acquire) && !self.holding.load(Acquire)
    }

    /// The ring frame that is audible now.
    pub fn audible(&self, rate: u32) -> u64 {
        let read = self.read.load(Acquire);
        let mut at = self.callback_frame.load(Acquire);
        if self.is_running() {
            let now = self.epoch.elapsed().as_nanos() as u64;
            let since = now.saturating_sub(self.callback_at.load(Acquire));
            at += (u128::from(since) * u128::from(rate) / 1_000_000_000) as u64;
        }
        at.min(read).saturating_sub(u64::from(self.latency.load(Relaxed)))
    }
}

pub struct Renderer {
    ring: Consumer<f32>,
    cuts: Consumer<Cut>,
    shared: std::sync::Arc<Shared>,
    pending: [Cut; MAX_CUTS],
    pending_len: usize,
    read: u64,
    /// Waiting for enough audio before (re)starting.
    holding: bool,
    need: usize,
    start_frames: usize,
    rebuffer_frames: usize,
    /// Three gains that are multiplied: the user's volume, play or pause, and the dip around a jump.
    volume: f32,
    level: f32,
    dip: f32,
    level_step: f32,
    dip_step: f32,
    /// Set when a cut arrived too late to be exact.
    late_jump: u64,
}

pub struct Buffering {
    pub start_frames: usize,
    pub rebuffer_frames: usize,
}

/// Moves `value` one step towards `target` and lands on it exactly.
#[inline]
fn approach(value: f32, target: f32, step: f32) -> f32 {
    if value < target { (value + step).min(target) } else { (value - step).max(target) }
}

impl Renderer {
    pub(crate) fn new(
        ring: Consumer<f32>,
        cuts: Consumer<Cut>,
        shared: std::sync::Arc<Shared>,
        rate: u32,
        start_at: u64,
        buffering: Buffering,
    ) -> Self {
        // Slightly more than needed, so that rounding does not add a frame.
        let step = |seconds: f32| 1.0001 / (seconds * rate as f32).round();
        Self {
            ring,
            cuts,
            pending: [Cut { from: 0, to: 0 }; MAX_CUTS],
            pending_len: 0,
            read: start_at,
            holding: true,
            need: buffering.start_frames,
            start_frames: buffering.start_frames,
            rebuffer_frames: buffering.rebuffer_frames,
            volume: shared.volume(),
            level: if shared.playing.load(Acquire) { 1.0 } else { 0.0 },
            dip: 1.0,
            level_step: step(LEVEL_SECONDS),
            dip_step: step(DIP_SECONDS),
            late_jump: 0,
            shared,
        }
    }

    /// Fills one device buffer with `channels` interleaved channels. Missing audio is silence.
    pub fn render(&mut self, out: &mut [f32], channels: usize) {
        let shared = self.shared.clone();
        shared.callback_frame.store(self.read, Release);
        shared.callback_at.store(shared.epoch.elapsed().as_nanos() as u64, Release);
        out.fill(0.0);
        if channels == 0 {
            return;
        }
        let playing = shared.playing.load(Acquire);
        let volume = shared.volume();
        let frames = out.len() / channels;
        let mut done = 0;
        while done < frames {
            // The order matters: a cut is always published before the audio behind it.
            let available = self.ring.slots() / STEREO;
            self.collect_cuts();
            let jump = shared.jump_to.load(Acquire).max(self.late_jump);
            let jumping = jump > self.read;
            if jumping && (self.holding || self.level == 0.0 || self.dip == 0.0 || available == 0) {
                self.drop_until(jump);
                self.holding = true;
                self.need = self.start_frames;
                continue;
            }
            let mut limit = frames - done;
            if !jumping && let Some(cut) = self.next_cut() {
                if cut.from == self.read {
                    self.drop_until(cut.to);
                    continue;
                }
                if cut.from < self.read {
                    self.late_jump = cut.to;
                    continue;
                }
                limit = limit.min((cut.from - self.read) as usize);
            }
            if !playing && self.level == 0.0 {
                break;
            }
            let finish = shared.finish.load(Acquire);
            if self.holding {
                // Nothing sounds, so nothing needs a fade.
                self.volume = volume;
                let complete = self.read + (available as u64) >= finish;
                if available == 0 || (available < self.need && !complete) {
                    self.level = f32::from(u8::from(playing));
                    break;
                }
                self.holding = false;
                // The first note of a song must not be softened. Everywhere else the music begins
                // in the middle of a wave and needs a fade.
                let from_the_top = shared.song_start.load(Acquire) == self.read;
                self.dip = f32::from(u8::from(from_the_top));
                if from_the_top {
                    self.level = f32::from(u8::from(playing));
                }
            }
            if available == 0 {
                self.holding = true;
                if self.read < finish {
                    self.need = self.rebuffer_frames;
                    shared.starved.fetch_add(1, Relaxed);
                } else {
                    self.need = self.start_frames;
                }
                break;
            }
            let n = limit.min(available);
            done += self.copy(&mut out[done * channels..], channels, n, jumping, playing, volume);
        }
        shared.read.store(self.read, Release);
        shared.holding.store(self.holding, Release);
    }

    /// Copies up to `n` frames with the gains applied. Stops early when a dip or fade is complete.
    fn copy(
        &mut self,
        out: &mut [f32],
        channels: usize,
        n: usize,
        jumping: bool,
        playing: bool,
        volume: f32,
    ) -> usize {
        let Ok(chunk) = self.ring.read_chunk(n * STEREO) else { return n };
        let (a, b) = chunk.as_slices();
        let (dip_to, level_to) = (f32::from(u8::from(!jumping)), f32::from(u8::from(playing)));
        let mut used = 0;
        for (frame, src) in out.chunks_exact_mut(channels).zip(pairs(a, b)).take(n) {
            self.volume = approach(self.volume, volume, self.level_step);
            self.level = approach(self.level, level_to, self.level_step);
            self.dip = approach(self.dip, dip_to, self.dip_step);
            let gain = self.volume * self.level * self.dip;
            if channels == 1 {
                frame[0] = (src[0] + src[1]) * 0.5 * gain;
            } else {
                frame[0] = src[0] * gain;
                frame[1] = src[1] * gain;
            }
            used += 1;
            if (jumping && self.dip == 0.0) || (!playing && self.level == 0.0) {
                break;
            }
        }
        chunk.commit(used * STEREO);
        self.read += used as u64;
        used
    }

    fn drop_until(&mut self, frame: u64) {
        let n = (frame.saturating_sub(self.read) as usize * STEREO).min(self.ring.slots());
        if let Ok(chunk) = self.ring.read_chunk(n) {
            chunk.commit_all();
        }
        self.read = self.read.max(frame);
    }

    fn collect_cuts(&mut self) {
        while let Ok(cut) = self.cuts.pop() {
            // A newer cut replaces older ones that begin at the same place or later.
            while self.pending_len > 0 && self.pending[self.pending_len - 1].from >= cut.from {
                self.pending_len -= 1;
            }
            if self.pending_len == MAX_CUTS {
                self.late_jump = cut.to;
            } else {
                self.pending[self.pending_len] = cut;
                self.pending_len += 1;
            }
        }
    }

    fn next_cut(&mut self) -> Option<Cut> {
        while self.pending_len > 0 && self.pending[0].to <= self.read {
            self.pending.copy_within(1..self.pending_len, 0);
            self.pending_len -= 1;
        }
        (self.pending_len > 0).then(|| self.pending[0])
    }

    /// How many frames, up to `most`, can be rendered now without a hole. Silence counts where the
    /// state asks for it. Used by the memory output, never by a device.
    pub(crate) fn ready_frames(&mut self, most: usize) -> Option<usize> {
        self.collect_cuts();
        let shared = &self.shared;
        if !shared.playing.load(Acquire) && (self.level == 0.0 || self.holding) {
            return Some(most);
        }
        let end = self.read + (self.ring.slots() / STEREO) as u64;
        let start = shared.jump_to.load(Acquire).max(self.late_jump).max(self.read);
        if shared.finish.load(Acquire) <= end.max(start) {
            return Some(most);
        }
        if start > self.read {
            // One at a time, so that no hole follows the jump.
            return Some(1);
        }
        let cut: u64 = self.pending[..self.pending_len]
            .iter()
            .map(|c| c.to.saturating_sub(c.from.max(start)))
            .sum();
        let useful = end.saturating_sub(start).saturating_sub(cut) as usize;
        let need = if self.holding { self.need } else { 1 };
        (useful >= need).then(|| most.min(useful))
    }

    /// For the message when a test finds the engine stuck.
    pub(crate) fn describe(&self) -> String {
        let s = &self.shared;
        format!(
            "read {}, in ring {}, holding {}, need {}, level {}, playing {}, jump {}, finish {}, cuts {:?}",
            self.read,
            self.ring.slots() / STEREO,
            self.holding,
            self.need,
            self.level,
            s.playing.load(Acquire),
            s.jump_to.load(Acquire),
            s.finish.load(Acquire),
            &self.pending[..self.pending_len],
        )
    }

    /// The device layer reports how long a sample takes from the callback to the ear.
    pub fn set_latency(&self, frames: u32) {
        self.shared.latency.store(frames, Relaxed);
    }

    pub(crate) fn shared(&self) -> &std::sync::Arc<Shared> {
        &self.shared
    }
}

/// Stereo frames of two slices that together hold whole frames, although the border between them
/// can only fall between frames because every write and read is a whole frame.
fn pairs<'a>(a: &'a [f32], b: &'a [f32]) -> impl Iterator<Item = &'a [f32]> {
    a.chunks_exact(STEREO).chain(b.chunks_exact(STEREO))
}
