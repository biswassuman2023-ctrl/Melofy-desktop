//! Rate conversion with exact frame counts.
//!
//! The library works in fixed blocks and answers with a delay. This wrapper hides both: output
//! frame `k` always stands for the input time `k * from / to`, and [`Converter::finish`] ends with
//! exactly the frames that belong to the input.

use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Indexing, Resampler};

use crate::render::STEREO;

/// Input frames per call; about 23 ms at 44.1 kHz.
const CHUNK: usize = 1024;
/// Two filter blocks per chunk: about 12 ms of delay inside the converter, which costs nothing
/// because the ring is longer.
const SUB_CHUNKS: usize = 2;

pub struct Converter {
    fft: Fft<f32>,
    ratio: (u64, u64),
    input: Vec<f32>,
    block: Vec<f32>,
    /// Frames still to drop from the output: the delay, plus a warm-up if there is one.
    trim: usize,
    /// Output frames that stand for the warm-up and never appear.
    history: u64,
    fed: u64,
    made: u64,
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// Input frames after which input and output positions meet again.
pub fn period(from: u32, to: u32) -> u64 {
    u64::from(from / gcd(from, to))
}

/// First output frame that is not before input frame `n`.
pub fn position(n: u64, from: u32, to: u32) -> u64 {
    (u128::from(n) * u128::from(to)).div_ceil(u128::from(from)) as u64
}

impl Converter {
    pub fn new(from: u32, to: u32) -> Option<Self> {
        let fft = Fft::new_custom(
            from as usize,
            to as usize,
            CHUNK,
            SUB_CHUNKS,
            STEREO,
            rubato::WindowFunction::BlackmanHarris2,
            FixedSync::Input,
        )
        .ok()?;
        Some(Self {
            trim: fft.output_delay(),
            block: vec![0.0; fft.output_frames_max() * STEREO],
            fft,
            ratio: (from.into(), to.into()),
            input: Vec::new(),
            history: 0,
            fed: 0,
            made: 0,
        })
    }

    /// Input frames on each side that influence an output frame.
    pub fn reach(&self) -> u64 {
        2 * (self.fft.fft_size_in() as u64)
    }

    /// Treats the first `frames` of input as history: they shape the filter but are not returned.
    /// Must be a multiple of [`period`].
    pub fn warm_up(&mut self, frames: u64) {
        self.history = frames * self.ratio.1 / self.ratio.0;
        self.trim += self.history as usize;
    }

    pub fn push(&mut self, input: &[f32], out: &mut Vec<f32>) {
        self.fed += (input.len() / STEREO) as u64;
        self.input.extend_from_slice(input);
        let need = self.fft.input_frames_next() * STEREO;
        let mut used = 0;
        while self.input.len() - used >= need {
            let block = std::mem::take(&mut self.input);
            self.convert(&block[used..used + need], None, out);
            self.input = block;
            used += need;
        }
        self.input.drain(..used);
    }

    /// Returns what is still inside.
    pub fn finish(mut self, out: &mut Vec<f32>) {
        let total = (u128::from(self.fed) * u128::from(self.ratio.1))
            .div_ceil(u128::from(self.ratio.0)) as u64;
        let total = total.saturating_sub(self.history);
        let rest = std::mem::take(&mut self.input);
        let mut partial = Some(rest.len() / STEREO);
        while self.made < total {
            let before = out.len();
            self.convert(&rest, Some(partial.take().unwrap_or(0)), out);
            if self.made > total {
                out.truncate(out.len() - (self.made - total) as usize * STEREO);
                self.made = total;
            }
            if out.len() == before && self.trim == 0 {
                break;
            }
        }
    }

    fn convert(&mut self, input: &[f32], partial: Option<usize>, out: &mut Vec<f32>) {
        let frames = input.len() / STEREO;
        let max = self.block.len() / STEREO;
        let indexing = partial.map(|n| Indexing::new().partial_len(n));
        let (Ok(src), Ok(mut dst)) = (
            InterleavedSlice::new(input, STEREO, frames),
            InterleavedSlice::new_mut(&mut self.block, STEREO, max),
        ) else {
            return;
        };
        let Ok((_, n)) = self.fft.process_into_buffer(&src, &mut dst, indexing.as_ref()) else {
            return;
        };
        let drop = self.trim.min(n);
        self.trim -= drop;
        out.extend_from_slice(&self.block[drop * STEREO..n * STEREO]);
        self.made += (n - drop) as u64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(rate: u32, hz: f64, frames: usize, start: usize) -> Vec<f32> {
        (start..start + frames)
            .flat_map(|i| {
                let t = i as f64 / f64::from(rate);
                let s = (0.5 * (t * hz * std::f64::consts::TAU).sin()) as f32;
                [s, -s]
            })
            .collect()
    }

    fn convert(input: &[f32], from: u32, to: u32, piece: usize) -> Vec<f32> {
        let mut c = Converter::new(from, to).unwrap();
        let mut out = Vec::new();
        for p in input.chunks(piece * STEREO) {
            c.push(p, &mut out);
        }
        c.finish(&mut out);
        out
    }

    /// Error in dB relative to the ideal tone, without the edges, where the tone starts abruptly.
    fn error_db(out: &[f32], rate: u32, hz: f64) -> f64 {
        let ideal = sine(rate, hz, out.len() / STEREO, 0);
        let mid = 4000 * STEREO..out.len() - 4000 * STEREO;
        let power = |v: &mut dyn Iterator<Item = f64>| v.map(|x| x * x).sum::<f64>();
        let err = power(&mut out[mid.clone()].iter().zip(&ideal[mid.clone()]).map(|(a, b)| f64::from(a - b)));
        let sig = power(&mut ideal[mid].iter().map(|&a| f64::from(a)));
        10.0 * (err / sig).log10()
    }

    #[test]
    fn frame_count_and_time_are_exact() {
        for (from, to) in [(44_100, 48_000), (48_000, 44_100), (96_000, 48_000), (22_050, 48_000), (44_100, 96_000)] {
            for frames in [1usize, 777, 1024, 30_000] {
                let out = convert(&sine(from, 440.0, frames, 0), from, to, 500);
                assert_eq!(out.len() / STEREO, position(frames as u64, from, to) as usize, "{from}->{to} {frames}");
            }
            for hz in [997.0, 10_000.0] {
                let out = convert(&sine(from, hz, from as usize, 0), from, to, 333);
                let db = error_db(&out, to, hz);
                println!("{from} -> {to} Hz, {hz} Hz tone: error {db:.1} dB");
                assert!(db < -90.0, "{from}->{to} {hz} Hz: {db:.1} dB");
            }
        }
    }

    #[test]
    fn warm_start_continues_the_signal() {
        let (from, to) = (44_100, 48_000);
        let input = sine(from, 997.0, 40_000, 0);
        let whole = convert(&input, from, to, 1000);
        let q = period(from, to);
        let mut c = Converter::new(from, to).unwrap();
        let warm = c.reach().next_multiple_of(q);
        let cut = q * 150;
        c.warm_up(warm);
        let mut out = Vec::new();
        c.push(&input[(cut - warm) as usize * STEREO..], &mut out);
        c.finish(&mut out);
        let at = position(cut, from, to) as usize * STEREO;
        assert_eq!(out.len(), whole.len() - at);
        let worst = out.iter().zip(&whole[at..]).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(worst < 1e-5, "{worst}");
    }
}
