//! Families without a picture: geometry only.

use std::f32::consts::{PI, TAU};

use super::canvas::{Canvas, Path, Point};
use super::palette::Palette;
use crate::rng::Rng;

/// Neighbouring tiles overlap by this much, so that no line shows between them.
const SEAM: f32 = 0.002;

/// Triangles like the faces of salt.
pub fn crystals(c: &mut Canvas, p: &Palette, r: &mut Rng) {
    let n = r.between(4, 6);
    let cell = 1.0 / n as f32;
    let tones = [p.main, p.second, p.ground, p.main, p.second, p.accent, p.ground];
    for row in 0..n {
        for column in 0..n {
            let (x, y) = (cell * column as f32, cell * row as f32);
            let first = r.pick(&tones);
            c.fill(Path::rect(x, y, cell + SEAM, cell + SEAM), first);
            let corners = [(x, y), (x + cell, y), (x + cell, y + cell), (x, y + cell)];
            let centre = (x + cell / 2.0, y + cell / 2.0);
            let flip = (row + column) % 2;
            if r.percent(18) {
                // A cut stone: four faces.
                c.fill(Path::rect(x, y, cell, cell), p.ink);
                for (i, tone) in [p.main, p.second, p.accent].into_iter().enumerate() {
                    c.fill(Path::polygon(&[corners[i], corners[(i + 1) % 4], centre]), tone);
                }
                continue;
            }
            let face = [corners[flip], corners[flip + 1], corners[(flip + 2) % 4]];
            c.fill(Path::polygon(&face), r.pick(&tones));
        }
    }
}

/// A sun wheel or a gear.
pub fn rays(c: &mut Canvas, p: &Palette, r: &mut Rng) {
    let (cx, cy) = r.pick(&[(0.5, 0.5), (0.5, 1.0), (0.0, 1.0), (1.0, 1.0), (0.5, 0.62)]);
    let count = r.between(9, 16);
    let reach = 1.6;
    for i in 0..count {
        let from = i as f32 / count as f32;
        let colour = if i % 3 == 0 { p.second } else { p.main };
        c.fill(Path::pie(cx, cy, reach, from, from + 0.5 / count as f32), colour);
    }
    let r0 = r.range(0.3, 0.38);
    let teeth = r.between(12, 20);
    let mut gear: Vec<Point> = Vec::with_capacity(teeth * 4);
    for i in 0..teeth {
        for (part, radius) in [(0.0, r0), (0.12, r0 + 0.045), (0.42, r0 + 0.045), (0.54, r0)] {
            let (sin, cos) = ((i as f32 + part) / teeth as f32 * TAU).sin_cos();
            gear.push((cx + radius * cos, cy + radius * sin));
        }
    }
    c.fill(Path::polygon(&gear), p.ink);
    c.fill(Path::circle(cx, cy, r0 * 0.78), p.accent);
    c.fill(Path::circle(cx, cy, r0 * 0.56), p.main);
    c.fill(Path::circle(cx, cy, r0 * 0.36), p.ground);
    c.fill(Path::circle(cx, cy, r0 * 0.14), p.ink);
}

/// Rows of round waves, from the back to the front.
pub fn scallops(c: &mut Canvas, p: &Palette, r: &mut Rng) {
    let n = r.between(3, 5);
    let radius = 0.5 / n as f32;
    let rows = n * 4 + 2;
    let special = (r.below(rows - 4) + 2, r.below(n));
    for row in 0..rows {
        let y = radius * (0.5 * row as f32);
        for column in 0..=n {
            let x = radius * (2.0 * column as f32 + (row % 2) as f32);
            let marked = (row, column) == special;
            let tones = if marked { [p.ink, p.accent, p.ink, p.accent] } else { [p.ink, p.main, p.second, p.main] };
            for (i, tone) in tones.into_iter().enumerate() {
                let size = radius * [1.0, 0.9, 0.64, 0.36][i];
                // The rows in front hide everything further down.
                c.fill(Path::arch(x, y + radius - size, size, y + radius * 1.1), tone);
            }
        }
    }
}

pub fn arches(c: &mut Canvas, p: &Palette, r: &mut Rng) {
    let tones = [p.main, p.ground, p.second, p.ground, p.accent, p.ground, p.ink];
    match r.below(3) {
        0 => {
            // One large gate.
            for (i, tone) in tones.into_iter().enumerate() {
                let half = 0.42 - 0.055 * i as f32;
                c.fill(Path::arch(0.5, 0.52 - half, half, 1.02), tone);
            }
        }
        1 => {
            // A row of arcades on two floors.
            for floor in 0..2 {
                let foot = 0.5 + 0.5 * floor as f32;
                c.fill(Path::rect(0.0, foot - 0.5, 1.0, 0.5), if floor == 0 { p.ground } else { p.main });
                let n = 2 + floor;
                for i in 0..n {
                    let (cx, half) = ((i as f32 + 0.5) / n as f32, 0.42 / n as f32);
                    let outer = if floor == 0 { p.main } else { p.ink };
                    c.fill(Path::arch(cx, foot - 0.42, half, foot), outer);
                    c.fill(Path::arch(cx, foot - 0.42 + half * 0.3, half * 0.7, foot), p.second);
                    c.fill(Path::arch(cx, foot - 0.42 + half * 0.6, half * 0.4, foot), p.accent);
                }
            }
        }
        _ => {
            // Two that lean against each other, one of them upside down.
            for (cx, down) in [(0.27, false), (0.73, true)] {
                for (i, tone) in tones.into_iter().take(6).enumerate() {
                    let half = 0.23 - 0.036 * i as f32;
                    let arch = Path::arch(cx, 0.4 - half, half, 1.02);
                    c.fill(if down { arch.turned(cx, 0.5, 0.5) } else { arch }, tone);
                }
            }
            c.fill(Path::circle(0.73, 0.88, 0.07), p.accent);
            c.fill(Path::circle(0.27, 0.12, 0.07), p.main);
        }
    }
}

/// Square tiles with quarter circles, half circles and leaves.
pub fn tiles(c: &mut Canvas, p: &Palette, r: &mut Rng) {
    let n = r.between(3, 5);
    let cell = 1.0 / n as f32;
    let pairs = [
        (p.ground, p.main),
        (p.main, p.ground),
        (p.second, p.ink),
        (p.ground, p.ink),
        (p.accent, p.main),
        (p.ink, p.accent),
        (p.second, p.ground),
    ];
    for row in 0..n {
        for column in 0..n {
            let (x, y) = (cell * column as f32, cell * row as f32);
            let (back, front) = r.pick(&pairs);
            c.fill(Path::rect(x, y, cell + SEAM, cell + SEAM), back);
            let (mx, my) = (x + cell / 2.0, y + cell / 2.0);
            let turn = 0.25 * r.below(4) as f32;
            let shape = match r.below(6) {
                0 | 1 => Path::pie(x, y, cell, 0.0, 0.25),
                2 => Path::pie(x, my, cell / 2.0, -0.25, 0.25),
                3 => Path::circle(mx, my, cell * 0.36),
                4 => Path::leaf((x, y), (x + cell, y + cell), cell * 0.32),
                _ => Path::polygon(&[(x, y), (x + cell, y), (x, y + cell)]),
            };
            c.fill(shape.turned(mx, my, turn), front);
        }
    }
}

/// Large discs whose common area has a colour of its own.
pub fn overlaps(c: &mut Canvas, p: &Palette, r: &mut Rng) {
    let turn = r.unit();
    let size = r.range(0.25, 0.3);
    let away = size * r.range(0.6, 0.78);
    let count = r.between(2, 3);
    let place = |i: usize| {
        let (sin, cos) = ((turn + i as f32 / count as f32) * TAU).sin_cos();
        Path::circle(0.5 + away * cos, 0.5 + away * sin, size)
    };
    let tones = [p.main, p.second, p.accent];
    for (i, tone) in tones.into_iter().take(count).enumerate() {
        c.fill(place(i), tone);
    }
    for i in 0..count {
        for j in i + 1..count {
            c.inside(&place(i), |c| c.fill(place(j), p.ink));
        }
    }
    if count == 3 {
        c.fill(Path::circle(0.5, 0.5, size * 0.12), p.ground);
    }
}

/// Stripes that change colour inside a disc.
pub fn split_disc(c: &mut Canvas, p: &Palette, r: &mut Rng) {
    let count = r.between(5, 9);
    let turn = r.pick(&[0.0, 0.125, 0.25, -0.125]);
    let step = 1.5 / count as f32;
    let stripes = |c: &mut Canvas, shift: f32, colour| {
        for i in 0..=count {
            let y = -0.25 + step * (i as f32 + shift);
            c.fill(Path::rect(-0.5, y, 2.0, step / 2.0).turned(0.5, 0.5, turn), colour);
        }
    };
    stripes(c, 0.0, p.main);
    let (cx, cy) = (r.range(0.4, 0.6), r.range(0.4, 0.6));
    let disc = Path::circle(cx, cy, r.range(0.28, 0.36));
    c.fill(disc.clone(), p.ink);
    c.inside(&disc, |c| stripes(c, 0.5, p.accent));
}

/// Squares inside squares, each turned a little more.
pub fn tunnel(c: &mut Canvas, p: &Palette, r: &mut Rng) {
    let twist = r.range(0.02, 0.045) * if r.percent(50) { 1.0 } else { -1.0 };
    let tones = [p.main, p.ground, p.second, p.ink, p.accent];
    let count = r.between(8, 11);
    // Each square fits exactly into the one before.
    let angle = (twist * TAU).abs();
    let shrink = 1.0 / (angle.sin() + angle.cos());
    let mut half = 0.46;
    for i in 0..count {
        let square = Path::rect(0.5 - half, 0.5 - half, 2.0 * half, 2.0 * half);
        c.fill(square.turned(0.5, 0.5, twist * i as f32), tones[i % tones.len()]);
        half *= shrink;
    }
    c.fill(Path::circle(0.5, 0.5, half * 0.6), p.ground);
}

/// Phases of the moon.
pub fn moons(c: &mut Canvas, p: &Palette, r: &mut Rng) {
    let n = r.between(3, 4);
    let cell = 0.84 / n as f32;
    let marked = r.below(n * n);
    for i in 0..n * n {
        let (cx, cy) = (0.08 + cell * ((i % n) as f32 + 0.5), 0.08 + cell * ((i / n) as f32 + 0.5));
        let size = cell * 0.4;
        c.fill(Path::circle(cx, cy, size), p.second);
        let phase = (i as f32 + 0.5) / (n * n) as f32;
        c.fill(lit_part(cx, cy, size, phase), if i == marked { p.accent } else { p.main });
    }
}

/// The lit part of a moon; 0.0 is new, 0.5 full.
fn lit_part(cx: f32, cy: f32, size: f32, phase: f32) -> Path {
    let waxing = phase < 0.5;
    let edge = (phase * TAU).cos() * if waxing { 1.0 } else { -1.0 };
    let rim = if waxing { 1.0 } else { -1.0 };
    let angle = |i: usize| -PI / 2.0 + PI * i as f32 / 48.0;
    let mut points: Vec<Point> =
        (0..=48).map(|i| (cx + rim * size * angle(i).cos(), cy + size * angle(i).sin())).collect();
    points.extend((0..=48).rev().map(|i| (cx + edge * size * angle(i).cos(), cy + size * angle(i).sin())));
    Path::polygon(&points)
}

/// A field of dots that swell and shrink.
pub fn dots(c: &mut Canvas, p: &Palette, r: &mut Rng) {
    let n = r.between(8, 12);
    let cell = 1.0 / n as f32;
    let (fx, fy) = (r.range(0.1, 0.9), r.range(0.1, 0.9));
    let kind = r.below(3);
    let far = r.range(0.7, 1.0);
    for row in 0..n {
        for column in 0..n {
            let (x, y) = (cell * (column as f32 + 0.5), cell * (row as f32 + 0.5));
            let distance = (x - fx).hypot(y - fy);
            let size = match kind {
                0 => 1.0 - distance / far,
                1 => 0.5 + 0.5 * ((x + y * 0.6) * TAU * 1.1 + fx * 6.0).sin(),
                _ => 0.5 + 0.5 * (distance * 16.0).cos(),
            };
            let colour = if size > 0.8 {
                p.accent
            } else if size > 0.4 {
                p.main
            } else {
                p.second
            };
            c.fill(Path::circle(x, y, cell * (0.1 + 0.38 * size.clamp(0.0, 1.0))), colour);
        }
    }
}

/// Bands that flow side by side through the picture.
pub fn streams(c: &mut Canvas, p: &Palette, r: &mut Rng) {
    let tones = [p.main, p.second, p.ground, p.accent, p.ink, p.ground, p.main];
    let wide = r.range(0.075, 0.095);
    let (bend, turn) = (r.range(0.16, 0.26), r.range(0.0, 1.0));
    let upright = r.percent(50);
    let start = 0.5 - wide * tones.len() as f32 / 2.0;
    for (i, tone) in tones.into_iter().enumerate() {
        let base = start + wide * i as f32;
        let curve = move |x: f32| base + bend * ((x * 0.8 + turn) * TAU).sin();
        // A little overlap, so that no ground shines through between two bands.
        let band = Path::band(curve, move |x| curve(x) + wide + 0.002);
        c.fill(if upright { band.turned(0.5, 0.5, 0.25) } else { band }, tone);
    }
    let y = if turn < 0.5 { 0.14 } else { 0.86 };
    c.fill(
        Path::circle(if upright { 1.0 - y } else { r.range(0.2, 0.8) }, if upright { 0.3 } else { y }, 0.07),
        p.accent,
    );
}
