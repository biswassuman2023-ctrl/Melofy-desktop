//! Notes on a time line.

use crate::rng::Rng;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Voice {
    /// Warm chord tone with a slow start.
    Pad,
    Bass,
    /// Soft singing tone that carries the melody.
    Lead,
    /// Electric piano.
    Keys,
    Bell,
    /// Deep and slow, for the ferry.
    Horn,
    Kick,
    Brush,
    Shaker,
    /// A drop on a tin roof.
    Drop,
}

#[derive(Clone, Copy, Debug)]
pub struct Note {
    pub voice: Voice,
    /// Seconds.
    pub start: f64,
    pub length: f64,
    /// Hertz.
    pub pitch: f32,
    pub gain: f32,
    /// -1 left to 1 right.
    pub side: f32,
}

/// A bed of noise: sea, rain or a badly tuned radio.
#[derive(Clone, Copy, Debug)]
pub struct Bed {
    pub gain: f32,
    /// Share of low tones kept by the filter: 0.02 is a far surf, 0.6 is hiss.
    pub bright: f32,
    /// Seconds from one swell to the next.
    pub swell: f64,
}

pub struct Score {
    pub notes: Vec<Note>,
    pub bed: Bed,
    /// Seconds between two echoes.
    pub echo: f64,
    /// Seconds of the first beat, and of each beat.
    pub origin: f64,
    pub beat: f64,
    pub beats_per_bar: f64,
}

pub fn hertz(key: i32) -> f32 {
    440.0 * 2f32.powf((key - 69) as f32 / 12.0)
}

impl Score {
    pub fn new(origin: f64, beat: f64, beats_per_bar: f64, bed: Bed) -> Self {
        // Three quarters of a beat: the echo answers between the beats.
        Self { notes: Vec::new(), bed, echo: beat * 0.75, origin, beat, beats_per_bar }
    }

    /// Bars may be negative: before the origin.
    pub fn time(&self, bar: i32, beat: f64) -> f64 {
        self.origin + (f64::from(bar) * self.beats_per_bar + beat) * self.beat
    }

    /// `beats` is the length; `key` counts semitones as MIDI does.
    #[allow(clippy::too_many_arguments)]
    pub fn add(&mut self, voice: Voice, bar: i32, beat: f64, beats: f64, key: i32, gain: f32, side: f32) {
        let (start, length) = (self.time(bar, beat), beats * self.beat);
        self.notes.push(Note { voice, start, length, pitch: hertz(key), gain, side });
    }

    /// A chord over some bars: pad, spread over the width.
    pub fn pad(&mut self, bar: i32, bars: f64, chord: &[i32], gain: f32) {
        for (i, key) in chord.iter().enumerate() {
            let side = if chord.len() < 2 { 0.0 } else { -0.6 + 1.2 * i as f32 / (chord.len() - 1) as f32 };
            self.add(Voice::Pad, bar, 0.0, bars * self.beats_per_bar, *key, gain, side);
        }
    }

    /// Broken chord in eighths. `pattern` names chord tones; tones beyond the chord are an octave up.
    pub fn broken(&mut self, voice: Voice, bar: i32, chord: &[i32], pattern: &[usize], gain: f32) {
        let step = self.beats_per_bar / pattern.len() as f64;
        for (i, tone) in pattern.iter().enumerate() {
            let key = chord[tone % chord.len()] + 12 * (tone / chord.len()) as i32;
            // The first tone of a bar a little stronger, as a hand would play it.
            let weight = if i == 0 { 1.15 } else { 0.85 + 0.1 * (i % 2) as f32 };
            let side = if i % 2 == 0 { -0.35 } else { 0.35 };
            self.add(voice, bar, i as f64 * step, step * 1.6, key, gain * weight, side);
        }
    }

    /// Four beats: kick, brush, and a shaker between them.
    pub fn soft_drums(&mut self, bar: i32, gain: f32) {
        for (beat, power) in [(0.0, 1.0), (2.0, 0.8), (2.75, 0.4)] {
            self.add(Voice::Kick, bar, beat, 0.5, 36, 0.5 * gain * power, 0.0);
        }
        for beat in [1.0, 3.0] {
            self.add(Voice::Brush, bar, beat, 0.4, 60, 0.16 * gain, 0.12);
        }
        for i in 0..8 {
            let power = if i % 2 == 0 { 0.5 } else { 1.0 };
            self.add(Voice::Shaker, bar, f64::from(i) * 0.5, 0.2, 60, 0.035 * gain * power, -0.3);
        }
    }

    /// The player needs the notes in order of time.
    pub fn sorted(mut self) -> Self {
        self.notes.sort_by(|a, b| a.start.total_cmp(&b.start));
        self
    }
}

/// Invents a singable line: small steps through `scale`, resting on tones of the chord.
pub struct Singer<'a> {
    scale: &'a [i32],
    at: usize,
    rng: Rng,
}

impl<'a> Singer<'a> {
    pub fn new(scale: &'a [i32], seed: u64) -> Self {
        Self { scale, at: scale.len() / 2, rng: Rng::new(seed) }
    }

    /// `rest`: a strong beat or the end of a line, where the tone should belong to the chord.
    pub fn next(&mut self, chord: &[i32], rest: bool) -> i32 {
        let belongs = |key: i32| chord.iter().any(|c| (c - key) % 12 == 0);
        let top = self.scale.len() - 1;
        for _ in 0..12 {
            let step = self.rng.pick(&[-2i32, -1, -1, -1, 0, 1, 1, 1, 2]);
            // Near the edges of the range the line turns back.
            let step = if self.at <= 1 {
                step.abs()
            } else if self.at + 1 >= top {
                -step.abs()
            } else {
                step
            };
            let to = (self.at as i32 + step).clamp(0, top as i32) as usize;
            if !rest || belongs(self.scale[to]) {
                self.at = to;
                break;
            }
        }
        self.scale[self.at]
    }
}
