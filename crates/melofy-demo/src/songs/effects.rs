//! Room, echo and a gentle limiter.

use super::RATE;

/// Lengths in samples: prime numbers between 29 and 77 ms, so that the echoes do not fall together
/// and the room does not ring at one pitch.
const LINES: [usize; 8] = [1279, 1523, 1777, 2039, 2333, 2659, 3001, 3389];

/// Time in which the sound of the room falls by 60 dB.
const ROOM_SECONDS: f32 = 2.6;

/// A reverb of eight delay lines that feed each other (feedback delay network, a textbook method
/// after J.-M. Jot).
pub struct Room {
    lines: [Vec<f32>; 8],
    at: [usize; 8],
    gains: [f32; 8],
    soft: [f32; 8],
}

impl Room {
    pub fn new() -> Self {
        Self {
            lines: LINES.map(|n| vec![0.0; n]),
            at: [0; 8],
            gains: LINES.map(|n| 10f32.powf(-3.0 * n as f32 / (ROOM_SECONDS * RATE as f32))),
            soft: [0.0; 8],
        }
    }

    pub fn next(&mut self, left: f32, right: f32) -> (f32, f32) {
        let mut outs = [0.0f32; 8];
        for (i, out) in outs.iter_mut().enumerate() {
            // Walls swallow high tones first.
            self.soft[i] += 0.42 * (self.lines[i][self.at[i]] - self.soft[i]);
            *out = self.soft[i] * self.gains[i];
        }
        // Householder matrix: every line hears all others, and no energy is added.
        let shared = outs.iter().sum::<f32>() * 0.25;
        for (i, out) in outs.iter().enumerate() {
            let input = if i % 2 == 0 { left } else { right };
            self.lines[i][self.at[i]] = input * 0.35 + out - shared;
            self.at[i] = (self.at[i] + 1) % LINES[i];
        }
        (outs[0] + outs[2] - outs[4] + outs[6], outs[1] + outs[3] - outs[5] + outs[7])
    }
}

/// An echo that jumps from side to side.
pub struct Echo {
    left: Vec<f32>,
    right: Vec<f32>,
    at: usize,
}

impl Echo {
    pub fn new(seconds: f64) -> Self {
        let length = ((seconds * f64::from(RATE)) as usize).max(1);
        Self { left: vec![0.0; length], right: vec![0.0; length], at: 0 }
    }

    pub fn next(&mut self, input: f32) -> (f32, f32) {
        let (l, r) = (self.left[self.at], self.right[self.at]);
        self.left[self.at] = input + r * 0.38;
        self.right[self.at] = l * 0.62;
        self.at = (self.at + 1) % self.left.len();
        (l, r)
    }
}

/// Leaves quiet sound alone and rounds off what is louder than 0.6; never reaches 0.92.
pub fn limit(x: f32) -> f32 {
    const FREE: f32 = 0.6;
    const SPACE: f32 = 0.32;
    let over = x.abs() - FREE;
    if over <= 0.0 { x } else { (FREE + SPACE * over / (over + SPACE)).copysign(x) }
}
