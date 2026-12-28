//! Faster or slower without another pitch.
//!
//! The sound is cut into pieces of some 60 ms. Each piece is taken from a little earlier or later
//! than the speed asks for, where its beginning resembles the end of the last piece most, and both
//! are blended over 8 ms ("waveform similarity overlap-add", Verhelst and Hejna, 1993).
//!
//! Runs in the device callback: all memory is taken at the start.

use crate::render::STEREO;

pub const SLOWEST: f32 = 0.5;
pub const FASTEST: f32 = 2.0;

const OVERLAP: f32 = 0.008;
/// Places are compared at first only at every fourth frame.
const COARSE: usize = 4;

pub struct Stretch {
    rate: f32,
    overlap: usize,
    /// Song frames that wait to be used.
    input: Vec<f32>,
    /// The end of the last piece, to be blended into the next one.
    tail: Vec<f32>,
    /// Frame of `input` that would follow `tail` in the song.
    follows: usize,
    /// Finished sound, and how much of it is gone.
    ready: Vec<f32>,
    taken: usize,
    /// The part of a frame that the speed left over.
    rest: f32,
    speed: f32,
}

impl Stretch {
    pub fn new(rate: u32) -> Self {
        let rate = rate as f32;
        let overlap = (rate * OVERLAP) as usize;
        let most = Self::shape(rate, SLOWEST);
        let far = (Self::shape(rate, FASTEST).0 as f32 * FASTEST) as usize;
        let room = most.0 + most.1 + far + overlap;
        Self {
            rate,
            overlap,
            input: Vec::with_capacity(2 * room * STEREO),
            tail: Vec::with_capacity(overlap * STEREO),
            follows: 0,
            ready: Vec::with_capacity(room * STEREO),
            taken: 0,
            rest: 0.0,
            speed: 1.0,
        }
    }

    /// Stands in for a moment, and takes no memory.
    pub fn idle() -> Self {
        Self {
            rate: 0.0,
            overlap: 0,
            input: Vec::new(),
            tail: Vec::new(),
            follows: 0,
            ready: Vec::new(),
            taken: 0,
            rest: 0.0,
            speed: 1.0,
        }
    }

    /// Forgets everything that was not heard yet.
    pub fn clear(&mut self) {
        self.input.clear();
        self.tail.clear();
        self.ready.clear();
        self.taken = 0;
        self.follows = 0;
        self.rest = 0.0;
    }

    /// Length of a piece, and how far its beginning may be moved. Slow sound needs longer ones.
    fn shape(rate: f32, speed: f32) -> (usize, usize) {
        let part = ((speed - SLOWEST) / (FASTEST - SLOWEST)).clamp(0.0, 1.0);
        ((rate * (0.090 - 0.050 * part)) as usize, (rate * (0.020 - 0.005 * part)) as usize)
    }

    /// True while something is held back here, or the speed is not the usual one.
    pub fn is_busy(&self, speed: f32) -> bool {
        speed != 1.0 || !self.tail.is_empty() || !self.input.is_empty() || self.taken < self.ready.len()
    }

    /// Song frames that were taken over but not heard yet.
    pub fn held(&self) -> usize {
        let ready = (self.ready.len() - self.taken) as f32 / STEREO as f32 * self.speed;
        self.input.len() / STEREO + ready as usize
    }

    /// The most song frames that one call for `frames` may take.
    pub fn need(rate: u32, speed: f32, frames: usize) -> usize {
        (frames as f32 * speed) as usize + Self::window(rate as f32, speed)
    }

    /// Song frames that must be there for one piece: all places it may begin at, and those that it
    /// passes over.
    fn window(rate: f32, speed: f32) -> usize {
        let (piece, search) = Self::shape(rate, speed);
        (piece + search).max(((piece as f32 - rate * OVERLAP) * speed) as usize + 2)
    }

    /// Fills `out`. `more` writes the next frames of the song into the slice it is given.
    pub fn fill(&mut self, out: &mut [f32], speed: f32, mut more: impl FnMut(&mut [f32])) {
        let speed = speed.clamp(SLOWEST, FASTEST);
        let mut done = 0;
        while done < out.len() {
            if self.taken < self.ready.len() {
                let n = (out.len() - done).min(self.ready.len() - self.taken);
                out[done..done + n].copy_from_slice(&self.ready[self.taken..self.taken + n]);
                self.taken += n;
                done += n;
                continue;
            }
            self.ready.clear();
            self.taken = 0;
            if speed == 1.0 {
                if self.tail.is_empty() && self.input.is_empty() {
                    return more(&mut out[done..]);
                }
                self.run_out(&mut more);
                continue;
            }
            self.speed = speed;
            let (piece, search) = Self::shape(self.rate, speed);
            self.wait_for(Self::window(self.rate, speed), &mut more);
            self.piece(piece, search);
        }
    }

    fn wait_for(&mut self, frames: usize, more: &mut impl FnMut(&mut [f32])) {
        let old = self.input.len();
        if old < frames * STEREO {
            self.input.resize(frames * STEREO, 0.0);
            more(&mut self.input[old..]);
        }
    }

    fn piece(&mut self, piece: usize, search: usize) {
        let o = self.overlap;
        let at = if self.tail.is_empty() { 0 } else { self.best(search) };
        let from = &self.input[at * STEREO..(at + piece) * STEREO];
        if self.tail.is_empty() {
            self.ready.extend_from_slice(&from[..(piece - o) * STEREO]);
        } else {
            for i in 0..o {
                let part = (i as f32 + 0.5) / o as f32;
                for side in 0..STEREO {
                    let k = i * STEREO + side;
                    self.ready.push(self.tail[k] * (1.0 - part) + from[k] * part);
                }
            }
            self.ready.extend_from_slice(&from[o * STEREO..(piece - o) * STEREO]);
        }
        self.tail.clear();
        self.tail.extend_from_slice(&from[(piece - o) * STEREO..]);
        let exact = (piece - o) as f32 * self.speed + self.rest;
        let step = (exact as usize).min(self.input.len() / STEREO);
        self.rest = exact - exact.floor();
        // What follows the tail may already lie before the next piece. Then it is gone.
        self.follows = (at + piece).saturating_sub(step);
        self.input.copy_within(step * STEREO.., 0);
        self.input.truncate(self.input.len() - step * STEREO);
    }

    /// Back to the usual speed: what is still held follows as it is.
    fn run_out(&mut self, more: &mut impl FnMut(&mut [f32])) {
        self.speed = 1.0;
        let from = self.follows * STEREO;
        if self.tail.len() <= from && from <= self.input.len() {
            // The tail and what follows it are both there, without a seam.
            self.ready.extend_from_slice(&self.tail);
            self.ready.extend_from_slice(&self.input[from..]);
        } else if !self.tail.is_empty() {
            let (_, search) = Self::shape(self.rate, FASTEST);
            self.wait_for(search + self.overlap, more);
            let from = self.best(search) * STEREO;
            for (k, sample) in self.tail.iter().enumerate() {
                let part = ((k / STEREO) as f32 + 0.5) / self.overlap as f32;
                self.ready.push(sample * (1.0 - part) + self.input[from + k] * part);
            }
            self.ready.extend_from_slice(&self.input[from + self.tail.len()..]);
        }
        self.tail.clear();
        self.input.clear();
        self.follows = 0;
        self.rest = 0.0;
    }

    /// Where the input resembles the tail most.
    fn best(&self, search: usize) -> usize {
        let mut best = (f32::MIN, 0);
        let mut look = |at: usize| {
            let score = likeness(&self.tail, &self.input[at * STEREO..(at + self.overlap) * STEREO]);
            if score > best.0 {
                best = (score, at);
            }
        };
        (0..search).step_by(COARSE).for_each(&mut look);
        let near = best.1;
        let mut look = |at: usize| {
            let score = likeness(&self.tail, &self.input[at * STEREO..(at + self.overlap) * STEREO]);
            if score > best.0 {
                best = (score, at);
            }
        };
        (near.saturating_sub(COARSE - 1)..(near + COARSE).min(search)).for_each(&mut look);
        best.1
    }
}

/// How alike two pieces are, whatever their loudness.
fn likeness(a: &[f32], b: &[f32]) -> f32 {
    // Eight sums side by side, which the processor adds in one step.
    let (mut same, mut power) = ([0f32; 8], [0f32; 8]);
    for (a, b) in a.chunks_exact(8).zip(b.chunks_exact(8)) {
        for i in 0..8 {
            same[i] += a[i] * b[i];
            power[i] += b[i] * b[i];
        }
    }
    same.iter().sum::<f32>() / (power.iter().sum::<f32>() + 1e-9).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn song(at: usize) -> f32 {
        let t = at as f32 / RATE as f32;
        0.4 * (t * 440.0 * std::f32::consts::TAU).sin() + 0.2 * (t * 97.0 * std::f32::consts::TAU).sin()
    }

    /// Sound of `frames` frames with the speed of each call, and how much of the song it took.
    fn run(frames: usize, speed: impl Fn(usize) -> f32) -> (Vec<f32>, usize) {
        let mut stretch = Stretch::new(RATE);
        let (mut out, mut at) = (vec![0.0; frames * STEREO], 0);
        for (i, part) in out.chunks_mut(480 * STEREO).enumerate() {
            stretch.fill(part, speed(i), |more| {
                for frame in more.chunks_exact_mut(STEREO) {
                    frame.fill(song(at));
                    at += 1;
                }
            });
        }
        (out, at)
    }

    /// Crossings of the zero line from below, in one second.
    fn pitch(sound: &[f32]) -> f32 {
        let left: Vec<f32> = sound.iter().step_by(STEREO).copied().collect();
        // A narrow look at 440 Hz against its neighbours.
        let power = |hz: f32| {
            let (mut a, mut b) = (0.0, 0.0);
            for (i, s) in left.iter().enumerate() {
                let turn = i as f32 * hz / RATE as f32 * std::f32::consts::TAU;
                a += s * turn.sin();
                b += s * turn.cos();
            }
            a * a + b * b
        };
        (300..900).step_by(5).map(|hz| (hz as f32, power(hz as f32))).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0
    }

    #[test]
    fn the_length_changes_and_the_pitch_stays() {
        for speed in [0.5, 0.75, 1.25, 1.5, 2.0] {
            let frames = RATE as usize * 3;
            let (sound, used) = run(frames, |_| speed);
            let real = used as f32 / frames as f32;
            assert!((real - speed).abs() < 0.05, "{speed}: {real}");
            assert!((pitch(&sound[RATE as usize..RATE as usize * 3]) - 440.0).abs() <= 5.0, "{speed}");
            let jump = sound.windows(3).map(|w| (w[2] - w[0]).abs()).fold(0.0, f32::max);
            assert!(jump < 0.06, "{speed}: a jump of {jump}");
        }
    }

    #[test]
    fn the_usual_speed_is_untouched_and_comes_back() {
        let (sound, used) = run(9_600, |_| 1.0);
        assert_eq!(used, 9_600);
        assert!((0..9_600).all(|i| sound[i * 2] == song(i)));

        let (sound, _) = run(RATE as usize * 2, |i| if (40..80).contains(&i) { 1.5 } else { 1.0 });
        let jump = sound.windows(3).map(|w| (w[2] - w[0]).abs()).fold(0.0, f32::max);
        assert!(jump < 0.06, "a jump of {jump}");
    }
}
