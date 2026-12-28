//! Families with built things.

use super::canvas::{Canvas, Path};
use super::palette::Palette;
use crate::rng::Rng;

pub fn lanterns(c: &mut Canvas, p: &Palette, r: &mut Rng) {
    let water = 0.84;
    c.fill(Path::rect(0.0, water, 1.0, 1.0), p.second);
    // Large in front, small further away; the order keeps the large one on top.
    let mirror = r.percent(50);
    let places = [(0.83, 0.2, 0.075), (0.52, 0.26, 0.1), (0.24, 0.46, 0.165), (0.74, 0.54, 0.13)];
    let tones = [p.accent, p.main, p.main, p.accent];
    for (i, (x, y, size)) in places.into_iter().enumerate() {
        let x = if mirror { 1.0 - x } else { x } + r.range(-0.02, 0.02);
        let y = y + r.range(-0.03, 0.03);
        let (body, rib) = (tones[i], if tones[i] == p.main { p.accent } else { p.main });
        let high = size * 0.84;
        c.fill(Path::rect(x - 0.003, 0.0, 0.006, y), p.ink);
        c.fill(Path::ellipse(x, y, size, high), body);
        // Paper folds: narrower and narrower ellipses in turn.
        c.fill(Path::ellipse(x, y, size * 0.74, high), rib);
        c.fill(Path::ellipse(x, y, size * 0.5, high), body);
        c.fill(Path::ellipse(x, y, size * 0.2, high), rib);
        for edge in [-1.0, 1.0] {
            c.fill(Path::rect(x - size * 0.42, y + edge * high * 0.95 - size * 0.07, size * 0.84, size * 0.14), p.ink);
        }
        c.fill(Path::rect(x - 0.004, y + high, 0.008, size * 0.55), p.ink);
        c.fill(Path::circle(x, y + high + size * 0.5, size * 0.09), p.ink);
        for line in 0..3 {
            let wide = size * (1.1 - 0.3 * line as f32);
            c.fill(Path::rect(x - wide / 2.0, water + 0.03 + 0.04 * line as f32, wide, 0.012), body);
        }
    }
}

/// A high house with a lift.
pub fn tower(c: &mut Canvas, p: &Palette, r: &mut Rng) {
    let columns = r.between(4, 6);
    let wide = r.range(0.4, 0.5);
    let left = r.range(0.2, 0.8 - wide);
    let top = r.range(0.1, 0.2);
    c.fill(Path::circle(if left > 0.28 { 0.14 } else { 0.86 }, 0.17, 0.08), p.accent);
    c.fill(Path::rect(0.0, r.range(0.45, 0.6), left + 0.02, 1.0), p.second);
    c.fill(Path::rect(left + wide - 0.02, r.range(0.36, 0.5), 1.0, 1.0), p.second);
    c.fill(Path::rect(left, top, wide, 1.0), p.main);
    let cell = wide / columns as f32;
    let shaft = r.below(columns);
    let floors = ((1.0 - top) / cell) as usize + 1;
    for floor in 0..floors {
        let y = top + cell * (floor as f32 + 0.28);
        for column in (0..columns).filter(|i| *i != shaft) {
            let lit = r.percent(26);
            let x = left + cell * column as f32;
            c.fill(Path::rect(x + cell * 0.2, y, cell * 0.6, cell * 0.5), if lit { p.accent } else { p.second });
        }
    }
    let x = left + cell * shaft as f32;
    c.fill(Path::rect(x + cell * 0.1, top - 0.03, cell * 0.8, 1.0), p.ink);
    c.fill(Path::rect(x + cell * 0.47, top, cell * 0.06, 1.0), p.second);
    let car = r.range(top + 0.12, 0.7);
    c.fill(Path::rect(x + cell * 0.1, car, cell * 0.8, cell * 1.15), p.accent);
    c.fill(Path::rect(x + cell * 0.46, car, cell * 0.08, cell * 1.15), p.ink);
}

/// Lightning in several colours before a disc.
pub fn bolts(c: &mut Canvas, p: &Palette, r: &mut Rng) {
    let size = r.range(0.34, 0.4);
    match r.below(3) {
        0 => c.fill(Path::circle(0.5, 0.5, size), p.second),
        1 => c.fill(Path::rect(0.5 - size, 0.5 - size, 2.0 * size, 2.0 * size), p.second),
        _ => c.fill(Path::rect(0.0, 0.5, 1.0, 0.5), p.second),
    }
    let turn = r.pick(&[0.0, 0.0, 0.25, 0.09, -0.09]);
    let steps = r.between(5, 7);
    let swing = r.range(0.1, 0.16);
    let lean = r.range(0.06, 0.14) * if r.percent(50) { 1.0 } else { -1.0 };
    let thick = r.range(0.075, 0.1);
    for (i, colour) in [p.ink, p.accent, p.main].into_iter().enumerate() {
        let shift = (i as f32 - 1.0) * thick;
        let point = |k: usize, side: f32| {
            let t = k as f32 / steps as f32;
            let zig = if k % 2 == 0 { swing } else { -swing };
            (0.5 + lean * (1.0 - 2.0 * t) + zig + shift + side * (thick / 2.0 + 0.001), -0.25 + 1.5 * t)
        };
        let mut points: Vec<_> = (0..=steps).map(|k| point(k, -1.0)).collect();
        points.extend((0..=steps).rev().map(|k| point(k, 1.0)));
        c.fill(Path::polygon(&points).turned(0.5, 0.5, turn), colour);
    }
}

/// Windows of a house at night, each lit in its own way.
pub fn windows(c: &mut Canvas, p: &Palette, r: &mut Rng) {
    let n = r.between(2, 4);
    let edge = 0.08;
    let cell = (1.0 - 2.0 * edge) / n as f32;
    let gap = cell * 0.13;
    let arched = r.percent(35);
    for row in 0..n {
        for column in 0..n {
            let (x, y) = (edge + cell * column as f32 + gap, edge + cell * row as f32 + gap);
            let size = cell - 2.0 * gap;
            let frame = if arched {
                Path::arch(x + size / 2.0, y, size / 2.0, y + size)
            } else {
                Path::rect(x, y, size, size)
            };
            let (dark, light) = [(p.second, p.main), (p.second, p.accent), (p.main, p.ink), (p.second, p.second)][r.below(4)];
            c.fill(frame.clone(), dark);
            let form = r.below(4);
            let lamp = r.range(0.3, 0.7);
            c.inside(&frame, |c| match form {
                // Light falling in from one side, a drawn curtain, a blind, a lamp.
                0 => c.fill(Path::polygon(&[(x, y), (x + size, y), (x, y + size)]), light),
                1 => c.fill(Path::rect(x, y, size * lamp, size), light),
                2 => (0..4).for_each(|i| {
                    c.fill(Path::rect(x, y + size * (0.08 + 0.24 * i as f32), size, size * 0.12), light);
                }),
                _ => {
                    c.fill(Path::rect(x + size * lamp - size * 0.015, y, size * 0.03, size * 0.4), light);
                    c.fill(Path::pie(x + size * lamp, y + size * 0.6, size * 0.24, 0.5, 1.0), light);
                }
            });
            c.fill(Path::rect(x - gap * 0.35, y + size, size + gap * 0.7, gap * 0.4), p.ink);
        }
    }
}

/// The world through the window of a bus or train.
pub fn window_seat(c: &mut Canvas, p: &Palette, r: &mut Rng) {
    let (x, y, w, h) = (0.1, 0.12, 0.8, 0.54);
    let glass = Path::round_rect(x, y, w, h, 0.1);
    c.fill(Path::round_rect(x - 0.025, y - 0.025, w + 0.05, h + 0.05, 0.12), p.ink);
    c.fill(glass.clone(), p.second);
    let (mx, turn) = (r.range(0.25, 0.75), r.unit());
    let streaks = r.between(4, 7);
    c.inside(&glass, |c| {
        c.fill(Path::circle(mx, 0.27, 0.075), p.accent);
        for (base, high, colour) in [(0.46, 0.05, p.main), (0.55, 0.035, p.ground)] {
            let hill = move |x: f32| base - high * ((x * 1.4 + turn + base * 3.0) * std::f32::consts::TAU).sin();
            c.fill(Path::band(hill, |_| 0.8), colour);
        }
        for i in 0..streaks {
            let (left, long) = (r.range(0.0, 0.8), r.range(0.08, 0.3));
            let y = 0.6 - 0.36 * i as f32 / streaks as f32;
            c.fill(Path::round_rect(left, y, long, 0.012, 0.006), if i % 3 == 1 { p.ink } else { p.accent });
        }
    });
    // Two seat backs in front.
    let pair = if r.percent(50) { [(0.3, p.main), (0.72, p.second)] } else { [(0.3, p.second), (0.72, p.main)] };
    for (cx, colour) in pair {
        c.fill(Path::round_rect(cx - 0.17, 0.74, 0.34, 0.4, 0.07), colour);
        c.fill(Path::round_rect(cx - 0.1, 0.68, 0.2, 0.1, 0.04), colour);
        c.fill(Path::rect(cx - 0.17, 0.86, 0.34, 0.012), p.ink);
    }
}

/// Organ pipes, or a city that looks like some.
pub fn pipes(c: &mut Canvas, p: &Palette, r: &mut Rng) {
    let count = r.between(5, 9);
    let wide = 1.0 / count as f32;
    let shape = r.below(3);
    let tones = [p.main, p.second, p.accent, p.main, p.ink];
    let shift = r.below(5);
    for i in 0..count {
        let t = i as f32 / (count - 1) as f32;
        let height = match shape {
            0 => 0.3 + 0.5 * (t * std::f32::consts::PI).sin(),
            1 => 0.3 + 0.5 * t,
            _ => 0.8 - 0.5 * (t * std::f32::consts::PI).sin(),
        } + r.range(-0.04, 0.04);
        let (cx, half) = (wide * (i as f32 + 0.5), wide * 0.43);
        let tone = tones[(i * 2 + shift) % 5];
        c.fill(Path::arch(cx, 1.0 - height, half, 1.02), tone);
        let mouth = 1.0 - height * 0.42;
        c.fill(Path::pie(cx, mouth, half * 0.55, 0.5, 1.0), p.ground);
        c.fill(Path::rect(cx - half * 0.55, mouth + 0.012, half * 1.1, 0.012), p.ground);
    }
}

/// A vase, a leaf and fruit on a table.
pub fn still_life(c: &mut Canvas, p: &Palette, r: &mut Rng) {
    let table = r.range(0.68, 0.76);
    let vase = if r.percent(50) { r.range(0.28, 0.4) } else { r.range(0.6, 0.72) };
    let side = if vase < 0.5 { 1.0 } else { -1.0 };
    // An arched window or a disc behind.
    if r.percent(50) {
        c.fill(Path::arch(vase + side * 0.12, 0.1, 0.27, table), p.second);
    } else {
        c.fill(Path::circle(vase + side * 0.14, 0.36, 0.25), p.second);
    }
    c.fill(Path::rect(0.0, table, 1.0, 1.0), p.main);
    c.fill(Path::rect(0.0, table + 0.07, 1.0, 0.012), p.ground);
    let foot = table + 0.03;
    let neck = foot - 0.34;
    for (i, lean) in [-0.2f32, -0.06, 0.09, 0.24].into_iter().enumerate() {
        let tip = (vase + lean + r.range(-0.02, 0.02), neck - r.range(0.2, 0.32));
        c.fill(Path::line((vase, neck + 0.02), tip, 0.008), p.ink);
        c.fill(Path::leaf((vase + lean * 0.35, neck - 0.07), tip, 0.035), if i % 2 == 0 { p.ink } else { p.accent });
    }
    c.fill(Path::ellipse(vase, foot - 0.12, 0.13, 0.12), p.ink);
    c.fill(Path::rect(vase - 0.045, neck, 0.09, 0.16), p.ink);
    c.fill(Path::rect(vase - 0.065, neck, 0.13, 0.022), p.ink);
    let stripe = Path::ellipse(vase, foot - 0.12, 0.13, 0.12);
    c.inside(&stripe, |c| {
        for i in 0..2 {
            c.fill(Path::rect(0.0, foot - 0.15 + 0.045 * i as f32, 1.0, 0.016), p.accent);
        }
    });
    for (dx, size, colour) in [(0.24, 0.075, p.accent), (0.37, 0.06, p.ground)] {
        let x = vase + side * dx;
        c.fill(Path::circle(x, foot - size * 0.6, size), colour);
        c.fill(Path::leaf((x, foot - size * 1.55), (x + 0.05, foot - size * 2.1), 0.012), p.ink);
    }
}
