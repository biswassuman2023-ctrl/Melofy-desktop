//! How loud a song is, by the way broadcasters measure it (ITU-R BS.1770, "LUFS").

use std::time::Duration;

use crate::decode::{Decoder, Step};
use crate::render::STEREO;

/// The loudness that all songs are brought to. YouTube Music and most services use the same.
pub const TARGET: f32 = -14.0;
/// Quiet songs are lifted by no more than this: what is loud in them needs its room.
const MOST: f32 = 6.0;
const LEAST: f32 = -15.0;

/// Places of a song that are listened to, and how long at each.
const PLACES: u32 = 10;
const EACH: Duration = Duration::from_millis(1200);
/// Parts below this are pauses and say nothing about the song.
const SILENCE: f32 = -70.0;
const QUIETER: f32 = 10.0;

/// The gain for a song of this loudness.
pub fn gain(loudness: f32) -> f32 {
    limited(TARGET - loudness)
}

pub fn limited(gain: f32) -> f32 {
    if gain.is_finite() { gain.clamp(LEAST, MOST) } else { 0.0 }
}

/// Listens to some places of the song. That is close enough to hearing all of it, and takes only
/// some hundredths of a second.
pub fn listen(decoder: &mut Decoder) -> Option<f32> {
    let info = decoder.info();
    let length = info.frames.filter(|_| info.seekable)?;
    let wanted = (EACH.as_secs_f32() * info.rate as f32) as usize * STEREO;
    let mut blocks = Vec::new();
    let mut heard = Vec::new();
    for place in 0..PLACES {
        let at = length * u64::from(2 * place + 1) / u64::from(2 * PLACES);
        if decoder.seek(at).is_err() {
            break;
        }
        heard.clear();
        while heard.len() < wanted {
            match decoder.step(&mut heard).ok()? {
                Step::End => break,
                Step::Audio | Step::Patched | Step::Skipped => {}
            }
        }
        blocks.extend(powers(&heard, info.rate));
    }
    whole(&blocks)
}

/// Mean power of each 400 ms, weighted as the ear does. The steps overlap by three quarters.
fn powers(sound: &[f32], rate: u32) -> Vec<f32> {
    let mut weight = Weight::new(rate);
    let step = (rate as usize / 10).max(1);
    let tenths: Vec<f64> = sound
        .chunks_exact(step * STEREO)
        .map(|part| part.chunks_exact(STEREO).map(|frame| weight.power(frame)).sum::<f64>() / step as f64)
        .collect();
    tenths.windows(4).map(|four| (four.iter().sum::<f64>() / 4.0) as f32).collect()
}

fn decibels(power: f32) -> f32 {
    -0.691 + 10.0 * power.max(1e-12).log10()
}

fn whole(blocks: &[f32]) -> Option<f32> {
    let mean = |above: f32| {
        let loud: Vec<f32> = blocks.iter().copied().filter(|power| decibels(*power) > above).collect();
        (!loud.is_empty()).then(|| decibels(loud.iter().sum::<f32>() / loud.len() as f32))
    };
    mean(mean(SILENCE)? - QUIETER)
}

/// Two filters: the head lifts high notes, and the ear hears deep ones less.
struct Weight {
    filters: [([f64; 3], [f64; 2]); 2],
    memory: [[[f64; 2]; STEREO]; 2],
}

impl Weight {
    /// The standard gives numbers for 48 kHz; these formulas give the same for any rate.
    fn new(rate: u32) -> Self {
        let turn = |hz: f64| (std::f64::consts::PI * hz / f64::from(rate)).tan();
        let shelf = {
            let (k, q) = (turn(1681.974450955533), 0.7071752369554196);
            let high = 10f64.powf(3.999843853973347 / 20.0);
            let middle = high.powf(0.4996667741545416);
            let a0 = 1.0 + k / q + k * k;
            (
                [(high + middle * k / q + k * k) / a0, 2.0 * (k * k - high) / a0, (high - middle * k / q + k * k) / a0],
                [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
            )
        };
        let low = {
            let (k, q) = (turn(38.13547087602444), 0.5003270373238773);
            let a0 = 1.0 + k / q + k * k;
            ([1.0, -2.0, 1.0], [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0])
        };
        Self { filters: [shelf, low], memory: Default::default() }
    }

    fn power(&mut self, frame: &[f32]) -> f64 {
        let mut sum = 0.0;
        for side in 0..STEREO {
            let mut x = f64::from(frame[side]);
            for ((b, a), memory) in self.filters.iter().zip(&mut self.memory) {
                let m = &mut memory[side];
                let y = b[0] * x + m[0];
                m[0] = b[1] * x - a[0] * y + m[1];
                m[1] = b[2] * x - a[1] * y;
                x = y;
            }
            sum += x * x;
        }
        sum
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The standard: a tone of 997 Hz at full scale on one side is -3.01 LUFS.
    #[test]
    fn the_reference_tone() {
        for rate in [44_100, 48_000, 96_000] {
            let tone: Vec<f32> = (0..rate * 2)
                .flat_map(|i| [(f64::from(i) * 997.0 / f64::from(rate) * std::f64::consts::TAU).sin() as f32, 0.0])
                .collect();
            let found = whole(&powers(&tone, rate)).unwrap();
            assert!((found + 3.01).abs() < 0.1, "{rate}: {found}");
        }
    }

    #[test]
    fn pauses_do_not_count() {
        let tone: Vec<f32> = (0..96_000).flat_map(|i| [(i as f32 * 0.13).sin() * 0.1; 2]).collect();
        let mut blocks = powers(&tone, 48_000);
        let before = whole(&blocks).unwrap();
        blocks.extend(powers(&vec![0.0; 192_000], 48_000));
        assert!((whole(&blocks).unwrap() - before).abs() < 0.01);
        assert_eq!(whole(&powers(&vec![0.0; 192_000], 48_000)), None);
    }

    #[test]
    fn gains_have_limits() {
        assert_eq!((gain(-9.0), gain(-14.0), gain(-40.0), gain(20.0)), (-5.0, 0.0, MOST, LEAST));
        assert_eq!(gain(f32::NAN), 0.0);
    }
}
