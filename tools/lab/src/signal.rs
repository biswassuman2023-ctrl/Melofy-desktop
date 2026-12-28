//! The test signal: our own slowly gliding tones plus soft noise.
//!
//! It never repeats inside a song, and left and right differ, so a missing, repeated, shifted or
//! swapped sample shows up when a decoded file is compared with the reference.

use crate::pcm::Pcm;
use std::f64::consts::TAU;

/// The song is cut here for every rate. 2^17 - 1 is odd and prime, so it is no multiple of any
/// codec's block (576, 588, 960, 1024, 1152, 4096): the cut always falls inside a block.
pub const CUT: usize = 131_071;

/// Six seconds and 377 frames; 377 keeps the end off the block borders as well.
pub fn total_frames(rate: u32) -> usize {
    rate as usize * 6 + 377
}

/// Tones of one channel: frequency in Hz, depth of the glide (share of the frequency), speed of the
/// glide in Hz, amplitude. The frequencies are no simple ratios of each other, so the sum does not
/// repeat. The amplitudes of a channel add up to 0.66; with the noise the peak stays below
/// -3 dBFS (0.708).
type Tone = (f64, f64, f64, f64);
const LEFT: [Tone; 6] = [
    (110.37, 0.031, 0.173, 0.24),
    (277.91, 0.023, 0.217, 0.16),
    (523.13, 0.041, 0.131, 0.11),
    (1187.77, 0.019, 0.293, 0.08),
    (2711.39, 0.037, 0.107, 0.05),
    (5903.21, 0.029, 0.239, 0.02),
];
const RIGHT: [Tone; 6] = [
    (131.71, 0.027, 0.149, 0.23),
    (331.43, 0.033, 0.191, 0.17),
    (619.57, 0.017, 0.263, 0.12),
    (1433.93, 0.043, 0.113, 0.07),
    (3251.87, 0.021, 0.227, 0.05),
    (6607.03, 0.039, 0.139, 0.02),
];

/// About -60 dBFS: well above the 16-bit step, well below the tones.
const NOISE: f64 = 0.001;
/// The first, the last and both samples at the cut are at least this far from zero.
const AWAY_FROM_ZERO: f64 = 0.1;

/// SplitMix64, a public-domain generator: tiny and the same on every machine.
pub struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Evenly spread in 0..1.
    pub fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn phases(seed: u64) -> [[f64; 6]; 2] {
    let mut random = Random::new(seed);
    std::array::from_fn(|_| std::array::from_fn(|_| random.unit() * TAU))
}

/// The tones of one channel at `t` seconds; the phase is the integral of the gliding frequency.
fn tones(channel: usize, phases: &[f64; 6], t: f64) -> f64 {
    let set = if channel == 0 { &LEFT } else { &RIGHT };
    set.iter()
        .zip(phases)
        .map(|(&(freq, depth, speed, amplitude), phase)| {
            let glide = depth * (1.0 - (TAU * speed * t).cos()) / (TAU * speed);
            amplitude * (TAU * freq * (t + glide) + phase).sin()
        })
        .sum()
}

/// The first seed whose signal is away from zero at the start, at the cut and at the end.
pub fn seed_for(rate: u32) -> u64 {
    let places = [0, CUT - 1, CUT, total_frames(rate) - 1];
    (1..)
        .find(|&seed| {
            let phases = phases(seed);
            (0..2).all(|c| {
                places.iter().all(|&i| tones(c, &phases[c], i as f64 / f64::from(rate)).abs() > AWAY_FROM_ZERO + NOISE)
            })
        })
        .expect("some seed fits")
}

/// The whole signal as integers of `bits`; mono takes the left channel.
pub fn make(rate: u32, bits: u16, channels: u16) -> Pcm {
    let seed = seed_for(rate);
    let phases = phases(seed);
    let mut random = Random::new(seed ^ 0x6D65_6C6F_6679); // "melofy": noise independent of the phases
    let full_scale = f64::from(1u32 << (bits - 1));
    let mut noise = [0.0f64; 2];
    let mut samples = Vec::with_capacity(total_frames(rate) * usize::from(channels));
    for i in 0..total_frames(rate) {
        let t = i as f64 / f64::from(rate);
        for c in 0..2 {
            // A gentle low-pass makes the noise soft; its output stays within the input's range.
            noise[c] += 0.5 * ((random.unit() * 2.0 - 1.0) * NOISE - noise[c]);
            if c < usize::from(channels) {
                samples.push(((tones(c, &phases[c], t) + noise[c]) * full_scale).round() as i32);
            }
        }
    }
    Pcm { rate, bits, channels, samples }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signal_is_repeatable_quiet_enough_and_away_from_zero_at_the_cuts() {
        for rate in [44_100, 48_000, 96_000] {
            let pcm = make(rate, 16, 2);
            assert_eq!(pcm, make(rate, 16, 2));
            assert_eq!(pcm.frames(), total_frames(rate));
            let peak = pcm.samples.iter().map(|s| s.abs()).max().unwrap();
            assert!(f64::from(peak) / 32768.0 < 0.708, "peak {peak}");
            for frame in [0, CUT - 1, CUT, pcm.frames() - 1] {
                for c in 0..2 {
                    assert!(pcm.samples[frame * 2 + c].abs() > 3000);
                }
            }
            let differing = pcm.samples.chunks(2).filter(|f| f[0] != f[1]).count();
            assert!(differing > pcm.frames() * 99 / 100);
        }
    }
}
