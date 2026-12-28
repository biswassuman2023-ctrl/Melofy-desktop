//! Turns a score into sound, block by block.

use super::effects::{Echo, Room, limit};
use super::score::{Note, Score, Voice};
use super::{RATE, wave::BLOCK};
use crate::rng::Rng;

const STEP: f32 = 1.0 / RATE as f32;
/// The end of a piece fades to silence.
const FADE_OUT: f64 = 3.0;
/// Overall level: only single beats reach the limiter, which starts at -4.4 dBFS. The loudness is printed
/// by `tests/songs.rs`.
const LEVEL: f32 = 0.68;

/// Sine of a phase in turns. Two parabolas and a correction: distortion below 0.1%, and several
/// times faster than the exact function.
fn sine(turns: f32) -> f32 {
    let x = turns - (turns + 0.5).floor();
    let y = x * (8.0 - 16.0 * x.abs());
    y * (0.775 + 0.225 * y.abs())
}

/// How a voice starts and ends, and how much of it goes into the room and the echo.
struct Shape {
    attack: f32,
    release: f32,
    room: f32,
    echo: f32,
}

fn shape(voice: Voice) -> Shape {
    let (attack, release, room, echo) = match voice {
        Voice::Pad => (1.3, 2.4, 0.5, 0.0),
        Voice::Bass => (0.012, 0.14, 0.05, 0.0),
        Voice::Lead => (0.035, 0.16, 0.45, 0.22),
        Voice::Keys => (0.004, 0.5, 0.35, 0.18),
        Voice::Bell => (0.002, 1.2, 0.6, 0.25),
        Voice::Horn => (0.6, 1.6, 0.8, 0.1),
        Voice::Kick => (0.003, 0.1, 0.05, 0.0),
        Voice::Brush => (0.006, 0.12, 0.3, 0.0),
        Voice::Shaker => (0.008, 0.05, 0.15, 0.0),
        Voice::Drop => (0.001, 0.05, 0.6, 0.15),
    };
    Shape { attack, release, room, echo }
}

/// A sounding note.
struct Sound {
    note: Note,
    shape: Shape,
    /// Samples since the start.
    age: u32,
    begin: u64,
    end: u64,
    phase: [f32; 2],
    filter: [f32; 2],
    noise: Rng,
}

impl Sound {
    fn new(note: Note) -> Self {
        let shape = shape(note.voice);
        let begin = (note.start * f64::from(RATE)).round().max(0.0) as u64;
        let end = begin + ((note.length as f32 + shape.release) * RATE as f32) as u64;
        // Pads begin at different phases, or a chord would start as one pulse.
        let phase = if note.voice == Voice::Pad { [note.pitch.fract(), (note.pitch * 0.37).fract()] } else { [0.0; 2] };
        Self { note, shape, age: 0, begin, end, phase, filter: [0.0; 2], noise: Rng::new(begin ^ 0x5EA) }
    }

    /// Rises and falls along a half cosine: no clicks.
    fn envelope(&self, t: f32) -> f32 {
        let smooth = |x: f32| x * x * (3.0 - 2.0 * x);
        let start = smooth((t / self.shape.attack).min(1.0));
        let after = (t - self.note.length as f32).max(0.0) / self.shape.release;
        start * smooth(1.0 - after.min(1.0))
    }

    /// One sample, left and right.
    fn next(&mut self) -> (f32, f32) {
        let t = self.age as f32 * STEP;
        self.age += 1;
        let level = self.note.gain * self.envelope(t);
        let pitch = self.note.pitch;
        let advance = |phase: &mut f32, hertz: f32| {
            *phase += hertz * STEP;
            *phase -= phase.floor();
            *phase
        };
        let mono = match self.note.voice {
            Voice::Pad => {
                // Slightly apart on both sides: wide and slowly moving.
                let a = advance(&mut self.phase[0], pitch * 0.9988);
                let b = advance(&mut self.phase[1], pitch * 1.0012);
                let glow = 0.3 + 0.12 * sine(t * 0.11 + pitch * 0.01);
                let tone = |p: f32| sine(p) + glow * sine(2.0 * p) + 0.4 * glow * sine(3.0 * p);
                let (a, b) = (tone(a) * level, tone(b) * level);
                let side = self.note.side;
                return ((a * (1.0 - side * 0.5) + b * 0.3) * 0.7, (b * (1.0 + side * 0.5) + a * 0.3) * 0.7);
            }
            Voice::Bass => {
                let p = advance(&mut self.phase[0], pitch);
                (sine(p) + 0.3 * sine(2.0 * p) + 0.08 * sine(3.0 * p)) * (0.55 + 0.45 * (-t * 3.0).exp())
            }
            Voice::Lead => {
                // Slides up into the tone, and trembles a little when it is held.
                let slide = 1.0 - 0.018 * (-t * 38.0).exp();
                let tremble = 1.0 + 0.0045 * (t * 2.2 - 0.5).clamp(0.0, 1.0) * sine(t * 5.1);
                let p = advance(&mut self.phase[0], pitch * slide * tremble);
                let open = 0.25 + 0.2 * (-t * 5.0).exp();
                let breath = (self.noise.unit() - 0.5) * 0.05;
                self.filter[0] += 0.2 * (breath - self.filter[0]);
                sine(p)
                    + open * sine(2.0 * p)
                    + 0.5 * open * sine(3.0 * p)
                    + 0.15 * open * sine(5.0 * p)
                    + self.filter[0]
            }
            Voice::Keys => {
                let p = advance(&mut self.phase[0], pitch);
                let bite = 0.02 + 0.16 * (-t * 6.0).exp();
                sine(p + bite * sine(p)) * (-t * 1.7).exp()
            }
            Voice::Bell => {
                let p = advance(&mut self.phase[0], pitch);
                let q = advance(&mut self.phase[1], pitch * 2.76);
                sine(p) * (-t * 1.9).exp() + 0.35 * sine(q) * (-t * 5.0).exp()
            }
            Voice::Horn => {
                let p = advance(&mut self.phase[0], pitch * (1.0 - 0.01 * (-t * 2.0).exp()));
                sine(p) + 0.6 * sine(2.0 * p) + 0.3 * sine(3.0 * p) + 0.12 * sine(4.0 * p)
            }
            Voice::Kick => {
                let p = advance(&mut self.phase[0], 46.0 + 75.0 * (-t * 32.0).exp());
                sine(p) * (-t * 8.0).exp()
            }
            Voice::Brush => self.band(0.35, 0.06) * (-t * 14.0).exp() * 3.0,
            Voice::Shaker => self.band(0.9, 0.5) * (-t * 34.0).exp() * 2.0,
            Voice::Drop => {
                let p = advance(&mut self.phase[0], pitch * (1.0 + 0.25 * (-t * 90.0).exp()));
                sine(p) * (-t * 42.0).exp()
            }
        };
        let (value, side) = (mono * level, self.note.side);
        (value * (1.0 - side).min(1.0), value * (1.0 + side).min(1.0))
    }

    /// Noise between two filters.
    fn band(&mut self, high: f32, low: f32) -> f32 {
        let white = self.noise.unit() * 2.0 - 1.0;
        self.filter[0] += high * (white - self.filter[0]);
        self.filter[1] += low * (self.filter[0] - self.filter[1]);
        self.filter[0] - self.filter[1]
    }
}

pub struct Player<'a> {
    score: &'a Score,
    /// Index of the first note that has not started.
    next_note: usize,
    sounds: Vec<Sound>,
    room: Room,
    echo: Echo,
    now: u64,
    total: u64,
    noise: Rng,
    surf: [f32; 4],
}

impl<'a> Player<'a> {
    pub fn new(score: &'a Score, seconds: u32) -> Self {
        Self {
            score,
            next_note: 0,
            sounds: Vec::new(),
            room: Room::new(),
            echo: Echo::new(score.echo),
            now: 0,
            total: u64::from(seconds) * u64::from(RATE),
            noise: Rng::new(7),
            surf: [0.0; 4],
        }
    }

    /// Continues where the last call stopped. Both slices have the same length, at most `BLOCK`.
    pub fn fill(&mut self, left: &mut [f32], right: &mut [f32]) {
        let count = left.len();
        let until = self.now + count as u64;
        while let Some(note) = self.score.notes.get(self.next_note) {
            if note.start * f64::from(RATE) >= until as f64 {
                break;
            }
            self.sounds.push(Sound::new(*note));
            self.next_note += 1;
        }
        left.fill(0.0);
        right.fill(0.0);
        let (mut room, mut echo) = ([[0.0f32; 2]; BLOCK], [0.0f32; BLOCK]);
        for sound in &mut self.sounds {
            let from = sound.begin.saturating_sub(self.now) as usize;
            let to = (sound.end.saturating_sub(self.now) as usize).min(count);
            for i in from..to {
                let (l, r) = sound.next();
                left[i] += l;
                right[i] += r;
                room[i][0] += l * sound.shape.room;
                room[i][1] += r * sound.shape.room;
                echo[i] += (l + r) * 0.5 * sound.shape.echo;
            }
        }
        self.sounds.retain(|s| s.end > until);
        for i in 0..count {
            let time = (self.now + i as u64) as f64 / f64::from(RATE);
            let (surf_l, surf_r) = self.bed(time);
            let (echo_l, echo_r) = self.echo.next(echo[i]);
            let (l, r) = (left[i] + surf_l + echo_l, right[i] + surf_r + echo_r);
            let (room_l, room_r) =
                self.room.next(room[i][0] + echo_l * 0.4 + surf_l * 0.2, room[i][1] + echo_r * 0.4 + surf_r * 0.2);
            let level = LEVEL * self.fade(time);
            left[i] = limit((l + room_l) * level);
            right[i] = limit((r + room_r) * level);
        }
        self.now = until;
    }

    fn bed(&mut self, time: f64) -> (f32, f32) {
        let bed = &self.score.bed;
        let phase = (time / bed.swell).fract() as f32;
        // Waves run up faster than they run out.
        let wave = if phase < 0.35 { phase / 0.35 } else { 1.0 - (phase - 0.35) / 0.65 };
        let wave = wave * wave * (3.0 - 2.0 * wave);
        let cut = bed.bright * (0.45 + 0.55 * wave);
        for i in 0..2 {
            let white = self.noise.unit() * 2.0 - 1.0;
            self.surf[i] += cut * (white - self.surf[i]);
            // Takes the rumble out.
            self.surf[i + 2] += 0.004 * (self.surf[i] - self.surf[i + 2]);
        }
        let gain = bed.gain * (0.35 + 0.65 * wave);
        ((self.surf[0] - self.surf[2]) * gain, (self.surf[1] - self.surf[3]) * gain)
    }

    fn fade(&self, time: f64) -> f32 {
        let end = self.total as f64 / f64::from(RATE);
        let (start, stop) = ((time / 0.4).min(1.0), ((end - time) / FADE_OUT).clamp(0.0, 1.0));
        (start * start * stop * stop) as f32
    }
}
