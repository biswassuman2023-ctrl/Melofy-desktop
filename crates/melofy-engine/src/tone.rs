//! Equaliser, balance and mono: the last step before the device.
//!
//! The wishes arrive in atomics, and the sound moves towards them in small steps, so that a slider
//! can be dragged without clicks. Nothing here allocates. With everything at its centre the samples
//! pass through untouched, bit for bit.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::*};

use crate::render::STEREO;

pub const BANDS: usize = 10;
/// Octaves from the deepest bass to the highest treble, in hertz.
pub const CENTRES: [f32; BANDS] = [31.25, 62.5, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
/// How far a band can be moved, in decibels.
pub const RANGE: f32 = 12.0;
/// One octave wide.
const Q: f64 = std::f64::consts::SQRT_2;
/// The filters are adjusted this often while a band moves.
const PIECE: usize = 32;
/// Decibels for each piece: the whole range in a tenth of a second, and no step that is heard.
const STEP: f32 = 0.1;
/// Gain of the sides, and mono, for each piece.
const SIDE_STEP: f32 = 0.02;
/// Above this, a loud place is bent instead of cut off.
const KNEE: f32 = 0.9;

/// What the user wants, written by any thread.
pub struct Wishes {
    bands: [AtomicU32; BANDS],
    /// Decibels taken off before the bands, so that a raised band has room.
    room: AtomicU32,
    balance: AtomicU32,
    mono: AtomicBool,
    /// Something may lift the sound above full scale.
    bend: AtomicBool,
}

impl Default for Wishes {
    fn default() -> Self {
        Self {
            bands: Default::default(),
            room: AtomicU32::new(0),
            balance: AtomicU32::new(0),
            mono: AtomicBool::new(false),
            bend: AtomicBool::new(false),
        }
    }
}

impl Wishes {
    /// `boosted`: songs may be made louder than they are.
    pub fn set(&self, bands: Option<[f32; BANDS]>, balance: f32, mono: bool, boosted: bool) {
        let bands = bands.unwrap_or_default().map(|db| if db.is_finite() { db.clamp(-RANGE, RANGE) } else { 0.0 });
        for (slot, db) in self.bands.iter().zip(bands) {
            slot.store(db.to_bits(), Release);
        }
        self.room.store(highest(&bands).to_bits(), Release);
        let balance = if balance.is_finite() { balance.clamp(-1.0, 1.0) } else { 0.0 };
        self.balance.store(balance.to_bits(), Release);
        self.mono.store(mono, Release);
        self.bend.store(boosted || bands.iter().any(|db| *db > 0.0), Release);
    }
}

fn load(value: &AtomicU32) -> f32 {
    f32::from_bits(value.load(Acquire))
}

/// The most that all bands together add at any pitch, in decibels.
fn highest(bands: &[f32; BANDS]) -> f32 {
    let filters: Vec<Filter> = CENTRES.iter().zip(bands).map(|(hz, db)| Filter::peak(*hz, *db, 48_000)).collect();
    let all = (0..200).map(|i| {
        let hz = 20.0 * 1000f64.powf(f64::from(i) / 199.0);
        filters.iter().map(|filter| filter.decibels(hz / 48_000.0)).sum::<f64>()
    });
    all.fold(0.0, f64::max) as f32
}

/// A peaking filter after the "Audio EQ Cookbook" by Robert Bristow-Johnson.
#[derive(Clone, Copy, Default)]
struct Filter {
    b: [f64; 3],
    a: [f64; 2],
}

impl Filter {
    fn peak(hz: f32, db: f32, rate: u32) -> Self {
        let turn = std::f64::consts::TAU * f64::from(hz) / f64::from(rate);
        let gain = 10f64.powf(f64::from(db) / 40.0);
        let alpha = turn.sin() / (2.0 * Q);
        let a0 = 1.0 + alpha / gain;
        let side = -2.0 * turn.cos() / a0;
        Self { b: [(1.0 + alpha * gain) / a0, side, (1.0 - alpha * gain) / a0], a: [side, (1.0 - alpha / gain) / a0] }
    }

    /// `pitch` as a part of the sample rate.
    fn decibels(&self, pitch: f64) -> f64 {
        let turn = std::f64::consts::TAU * pitch;
        let size = |c0: f64, c1: f64, c2: f64| {
            let real = c0 + c1 * turn.cos() + c2 * (2.0 * turn).cos();
            let other = c1 * turn.sin() + c2 * (2.0 * turn).sin();
            real * real + other * other
        };
        10.0 * (size(self.b[0], self.b[1], self.b[2]) / size(1.0, self.a[0], self.a[1])).log10()
    }
}

pub struct Tone {
    rate: u32,
    now: [f32; BANDS],
    filters: [Filter; BANDS],
    memory: [[[f64; 2]; STEREO]; BANDS],
    room: f32,
    sides: [f32; STEREO],
    /// 0 stereo, 1 the same on both sides.
    mono: f32,
}

fn towards(value: &mut f32, target: f32, step: f32) -> bool {
    let old = *value;
    *value = if old < target { (old + step).min(target) } else { (old - step).max(target) };
    *value != old
}

impl Tone {
    pub fn new(rate: u32, wishes: &Wishes) -> Self {
        let mut tone = Self {
            rate,
            now: [0.0; BANDS],
            filters: [Filter::default(); BANDS],
            memory: Default::default(),
            room: 0.0,
            sides: [1.0; STEREO],
            mono: 0.0,
        };
        // Nothing sounds yet, so everything may jump to its place.
        tone.follow(wishes, f32::INFINITY);
        tone
    }

    fn follow(&mut self, wishes: &Wishes, pace: f32) {
        for i in 0..BANDS {
            // A band above the range of the device would be unstable.
            let fits = CENTRES[i] < self.rate as f32 * 0.45;
            let wish = if fits { load(&wishes.bands[i]) } else { 0.0 };
            if towards(&mut self.now[i], wish, STEP * pace) {
                self.filters[i] = Filter::peak(CENTRES[i], self.now[i], self.rate);
                if self.now[i] == 0.0 {
                    self.memory[i] = Default::default();
                }
            }
        }
        towards(&mut self.room, load(&wishes.room), STEP * pace);
        let balance = load(&wishes.balance);
        towards(&mut self.sides[0], 1.0 - balance.max(0.0), SIDE_STEP * pace);
        towards(&mut self.sides[1], 1.0 + balance.min(0.0), SIDE_STEP * pace);
        towards(&mut self.mono, f32::from(u8::from(wishes.mono.load(Acquire))), SIDE_STEP * pace);
    }

    /// Changes stereo frames in place.
    pub fn apply(&mut self, frames: &mut [f32], wishes: &Wishes) {
        let bend = wishes.bend.load(Acquire);
        for piece in frames.chunks_mut(PIECE * STEREO) {
            let (room, mono, sides) = (self.room, self.mono, self.sides);
            self.follow(wishes, 1.0);
            let frames = (piece.len() / STEREO) as f32;
            // From the old value to the new one within this piece.
            let between = |old: f32, new: f32, i: usize| old + (new - old) * (i + 1) as f32 / frames;
            if self.room != 0.0 || room != 0.0 {
                let gain = |db: f32| 10f32.powf(-db / 20.0);
                let (old, new) = (gain(room), gain(self.room));
                for (i, frame) in piece.chunks_exact_mut(STEREO).enumerate() {
                    frame.iter_mut().for_each(|sample| *sample *= between(old, new, i));
                }
            }
            for i in 0..BANDS {
                if self.now[i] != 0.0 {
                    self.band(i, piece);
                }
            }
            if self.mono != 0.0 || mono != 0.0 {
                for (i, frame) in piece.chunks_exact_mut(STEREO).enumerate() {
                    let middle = (frame[0] + frame[1]) * 0.5;
                    let mono = between(mono, self.mono, i);
                    frame[0] += (middle - frame[0]) * mono;
                    frame[1] += (middle - frame[1]) * mono;
                }
            }
            if self.sides != [1.0; STEREO] || sides != [1.0; STEREO] {
                for (i, frame) in piece.chunks_exact_mut(STEREO).enumerate() {
                    frame[0] *= between(sides[0], self.sides[0], i);
                    frame[1] *= between(sides[1], self.sides[1], i);
                }
            }
            if bend {
                piece.iter_mut().filter(|sample| sample.abs() > KNEE).for_each(|sample| *sample = bent(*sample));
            }
        }
    }

    fn band(&mut self, i: usize, piece: &mut [f32]) {
        let (Filter { b, a }, memory) = (self.filters[i], &mut self.memory[i]);
        for frame in piece.chunks_exact_mut(STEREO) {
            for (sample, m) in frame.iter_mut().zip(memory.iter_mut()) {
                let x = f64::from(*sample);
                let y = b[0] * x + m[0];
                m[0] = b[1] * x - a[0] * y + m[1];
                m[1] = b[2] * x - a[1] * y;
                *sample = y as f32;
            }
        }
        // Silence must not leave numbers so small that the processor becomes slow.
        memory.iter_mut().flatten().filter(|m| m.abs() < 1e-20).for_each(|m| *m = 0.0);
    }
}

fn bent(sample: f32) -> f32 {
    let room = 1.0 - KNEE;
    (KNEE + room * ((sample.abs() - KNEE) / room).tanh()).copysign(sample)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(hz: f32, rate: u32, frames: usize) -> Vec<f32> {
        (0..frames)
            .flat_map(|i| {
                let s = 0.2 * (i as f32 * hz / rate as f32 * std::f32::consts::TAU).sin();
                [s, s]
            })
            .collect()
    }

    fn level(samples: &[f32]) -> f32 {
        let power = samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32;
        10.0 * power.log10()
    }

    #[test]
    fn at_the_centre_nothing_changes() {
        let wishes = Wishes::default();
        wishes.set(Some([0.0; BANDS]), 0.0, false, false);
        let mut tone = Tone::new(48_000, &wishes);
        let before = sine(440.0, 48_000, 5_000);
        let mut after = before.clone();
        tone.apply(&mut after, &wishes);
        assert_eq!(before, after);
    }

    #[test]
    fn a_band_lifts_its_own_pitch_and_leaves_the_others() {
        for rate in [44_100, 48_000, 96_000] {
            let wishes = Wishes::default();
            let mut bands = [0.0; BANDS];
            bands[5] = 6.0;
            wishes.set(Some(bands), 0.0, false, false);
            let room = load(&wishes.room);
            assert!((room - 6.0).abs() < 0.1, "{room}");
            for (hz, wanted) in [(1000.0, 6.0), (60.0, 0.0), (15_000.0, 0.0)] {
                let mut tone = Tone::new(rate, &wishes);
                let before = sine(hz, rate, 40_000);
                let mut after = before.clone();
                tone.apply(&mut after, &wishes);
                let gain = level(&after[20_000..]) - level(&before[20_000..]) + room;
                assert!((gain - wanted).abs() < 0.3, "{rate} {hz}: {gain}");
            }
        }
    }

    #[test]
    fn everything_up_stays_within_full_scale() {
        let wishes = Wishes::default();
        wishes.set(Some([RANGE; BANDS]), 0.0, false, true);
        let mut tone = Tone::new(48_000, &wishes);
        let mut loud: Vec<f32> = sine(100.0, 48_000, 20_000).iter().map(|s| s * 12.0).collect();
        tone.apply(&mut loud, &wishes);
        assert!(loud.iter().all(|s| s.abs() <= 1.0));
    }

    #[test]
    fn moving_a_band_makes_no_click() {
        let wishes = Wishes::default();
        let mut tone = Tone::new(48_000, &wishes);
        let mut sound = sine(100.0, 48_000, 9_600);
        let usual = sound.chunks(2).zip(sound[2..].chunks(2)).map(|(a, b)| (a[0] - b[0]).abs()).fold(0.0, f32::max);
        tone.apply(&mut sound[..4_800], &wishes);
        wishes.set(Some([0.0, 6.0, -12.0, 0.0, 0.0, 3.0, 0.0, 0.0, 0.0, 12.0]), 0.5, true, false);
        tone.apply(&mut sound[4_800..], &wishes);
        let jump = sound.chunks(2).zip(sound[2..].chunks(2)).map(|(a, b)| (a[0] - b[0]).abs()).fold(0.0, f32::max);
        assert!(jump < usual * 3.0, "{jump} {usual}");
    }

    #[test]
    fn balance_and_mono() {
        let wishes = Wishes::default();
        wishes.set(None, 1.0, false, false);
        let mut frame = [0.5, 0.25];
        Tone::new(48_000, &wishes).apply(&mut frame, &wishes);
        assert_eq!(frame, [0.0, 0.25]);
        wishes.set(None, 0.0, true, false);
        let mut frame = [0.5, 0.25];
        Tone::new(48_000, &wishes).apply(&mut frame, &wishes);
        assert_eq!(frame, [0.375, 0.375]);
    }
}
