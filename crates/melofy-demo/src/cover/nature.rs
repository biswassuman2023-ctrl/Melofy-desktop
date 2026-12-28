//! Families with landscapes and plants.

use super::canvas::{Canvas, Path};
use super::palette::Palette;
use crate::rng::Rng;

/// `docs/concept/cover.svg`, number by number. Its curves are quadratic with a control point 26
/// units (of 600) above and below the line, which makes parabolas 13 units high.
pub fn harbour(c: &mut Canvas, p: &Palette, _: &mut Rng) {
    let u = 1.0 / 600.0;
    let (cx, cy) = (380.0 * u, 250.0 * u);
    c.fill(Path::circle(cx, cy, 150.0 * u), p.main);
    for r in [118.0, 86.0, 54.0, 22.0] {
        c.fill(Path::ring(cx, cy, (r + 3.5) * u, (r - 3.5) * u), p.ground);
    }
    c.fill(Path::rect(0.0, 330.0 * u, 1.0, 270.0 * u), p.ink);
    for (y, thick, colour) in [(372.0, 9.0, p.ground), (432.0, 14.0, p.second), (506.0, 20.0, p.main)] {
        let wave = move |x: f32| (y - 13.0 * swell(x * 4.0)) * u;
        c.fill(Path::band(wave, move |x| wave(x) + thick * u), colour);
    }
    c.fill(Path::rect(92.0 * u, 96.0 * u, 9.0 * u, 234.0 * u), p.ink);
    c.fill(Path::polygon(&[(96.0 * u, 96.0 * u), (166.0 * u, 136.0 * u), (96.0 * u, 176.0 * u)]), p.ink);
}

/// Parabolas of height 1 up and down in turn, each of length 1.
fn swell(x: f32) -> f32 {
    let t = x.rem_euclid(1.0);
    let sign = if x.rem_euclid(2.0) < 1.0 { 1.0 } else { -1.0 };
    sign * 4.0 * t * (1.0 - t)
}

/// Sun, water and one thing on the horizon.
pub fn sea(c: &mut Canvas, p: &Palette, r: &mut Rng) {
    let horizon = r.range(0.42, 0.62);
    let (sx, sr) = (r.range(0.25, 0.75), r.range(0.17, 0.28));
    let sy = horizon - sr * r.range(-0.1, 0.7);
    c.fill(Path::circle(sx, sy, sr), p.accent);
    if r.percent(50) {
        // Bars across the lower half of the sun.
        for i in 0..4 {
            let y = sy + sr * (0.1 + 0.22 * i as f32);
            c.fill(Path::rect(0.0, y, 1.0, sr * (0.04 + 0.025 * i as f32)), p.ground);
        }
    }
    let side = if sx > 0.5 { r.range(0.12, 0.26) } else { r.range(0.74, 0.88) };
    match r.below(3) {
        0 => {
            // Sail
            let h = r.range(0.2, 0.3);
            c.fill(
                Path::polygon(&[(side, horizon - h), (side + h * 0.5, horizon - 0.03), (side, horizon - 0.03)]),
                p.ink,
            );
            c.fill(
                Path::polygon(&[
                    (side - 0.012, horizon - h * 0.8),
                    (side - 0.012, horizon - 0.03),
                    (side - h * 0.32, horizon - 0.03),
                ]),
                p.main,
            );
            c.fill(
                Path::polygon(&[
                    (side - 0.11, horizon - 0.018),
                    (side + 0.17, horizon - 0.018),
                    (side + 0.12, horizon + 0.03),
                    (side - 0.07, horizon + 0.03),
                ]),
                p.ink,
            );
        }
        1 => {
            // Lighthouse
            let top = horizon - r.range(0.22, 0.32);
            c.fill(
                Path::polygon(&[
                    (side - 0.028, top),
                    (side + 0.028, top),
                    (side + 0.045, horizon),
                    (side - 0.045, horizon),
                ]),
                p.ink,
            );
            c.fill(Path::rect(side - 0.042, top - 0.012, 0.084, 0.016), p.ink);
            c.fill(Path::rect(side - 0.018, top - 0.045, 0.036, 0.034), p.accent);
            c.fill(Path::polygon(&[(side - 0.03, top - 0.045), (side, top - 0.08), (side + 0.03, top - 0.045)]), p.ink);
        }
        _ => c.fill(Path::ellipse(side, horizon, r.range(0.14, 0.22), r.range(0.06, 0.1)), p.ink),
    }
    c.fill(Path::rect(0.0, horizon, 1.0, 1.0), p.main);
    let rows = r.between(3, 5);
    let length = r.range(1.6, 3.2);
    let colours = [p.second, p.ground, p.ink, p.second, p.accent];
    for i in 0..rows {
        let y = horizon + (1.0 - horizon) * (i as f32 + 0.6) / rows as f32;
        let (high, thick) = (0.012 + 0.006 * i as f32, 0.012 + 0.009 * i as f32);
        let shift = i as f32 * 0.35;
        let wave = move |x: f32| y - high * ((x * length + shift) * std::f32::consts::TAU).sin();
        c.fill(Path::band(wave, move |x| wave(x) + thick), colours[i]);
    }
}

pub fn peaks(c: &mut Canvas, p: &Palette, r: &mut Rng) {
    let (mx, my, mr) = (r.range(0.2, 0.8), r.range(0.2, 0.32), r.range(0.09, 0.15));
    c.fill(Path::circle(mx, my, mr), p.accent);
    if r.percent(60) {
        for i in 1..4 {
            let ring = mr + 0.05 * i as f32;
            c.fill(Path::ring(mx, my, ring + 0.004, ring - 0.004), p.accent);
        }
    }
    let foot = r.range(0.74, 0.84);
    // Whiter than any ground, so that the peaks do not melt into the sky.
    let snow_white = p.whitest();
    for (layer, colour, cap) in [(0, p.second, p.second), (1, p.main, snow_white)] {
        let count = 3 - layer;
        for i in 0..count {
            let x = (i as f32 + r.range(0.25, 0.75)) / count as f32;
            let top = r.range(0.32, 0.46) + layer as f32 * 0.1;
            let (left, right) = (r.range(0.26, 0.4), r.range(0.26, 0.4));
            // Snow and rock share the slopes and meet in a zigzag. They only just overlap: on top of
            // each other the lower one would shine through along the edges.
            let at = |side: f32, t: f32| (x + side * t, top + (foot - top) * t);
            let (a, b) = (at(-left, 0.3), at(right, 0.3));
            let low = a.1 + 0.035;
            let mid = |t: f32, y: f32| (b.0 + (a.0 - b.0) * t, y);
            let zigzag = [b, mid(0.25, low), mid(0.45, a.1 - 0.01), mid(0.7, low), a];
            let mut rock = zigzag.map(|(x, y)| (x, y - 0.003)).to_vec();
            rock.extend([(x - left, foot), (x + right, foot)]);
            c.fill(Path::polygon(&rock), colour);
            let mut snow = vec![(x, top)];
            snow.extend(zigzag);
            c.fill(Path::polygon(&snow), cap);
        }
    }
    c.fill(Path::rect(0.0, foot, 1.0, 1.0), p.ink);
    // A radio mast on the plain.
    let x = if mx > 0.5 { r.range(0.1, 0.25) } else { r.range(0.75, 0.9) };
    c.fill(Path::polygon(&[(x, foot - 0.26), (x + 0.03, foot), (x - 0.03, foot)]), p.ink);
    c.fill(Path::circle(x, foot - 0.265, 0.013), p.accent);
    for i in 0..3 {
        let y = foot + (1.0 - foot) * (0.25 + 0.25 * i as f32);
        c.fill(Path::rect(0.0, y, r.range(0.35, 0.95), 0.008), p.second);
    }
}

/// A road that climbs over hills to a low sun.
pub fn road(c: &mut Canvas, p: &Palette, r: &mut Rng) {
    let sun = (r.range(0.3, 0.7), r.range(0.24, 0.32));
    c.fill(Path::circle(sun.0, sun.1, r.range(0.12, 0.18)), p.accent);
    let tones = [p.second, p.main, p.ink];
    let phase = r.unit();
    for (i, tone) in tones.into_iter().enumerate() {
        let base = 0.4 + 0.17 * i as f32;
        let (high, turn) = (0.05 + 0.015 * i as f32, phase + 0.37 * i as f32);
        let hill = move |x: f32| base - high * ((x * 0.9 + turn) * std::f32::consts::TAU).sin();
        c.fill(Path::band(hill, |_| 1.02), tone);
    }
    let (sway, end) = (r.range(0.14, 0.24), sun.0);
    let sway = if r.percent(50) { sway } else { -sway };
    let line = move |t: f32| {
        // Seen from above the front hill: bends get smaller with distance.
        let near = 1.0 - t;
        (end + (0.5 - end) * near + sway * near * (near * 9.0).sin(), 0.42 + 0.62 * near * near)
    };
    c.fill(Path::ribbon(line, |t| 0.004 + 0.085 * (1.0 - t).powi(2)), p.ground);
    c.fill(Path::ribbon(line, |t| 0.0008 + 0.006 * (1.0 - t).powi(2)), p.accent);
}

pub fn orchard(c: &mut Canvas, p: &Palette, r: &mut Rng) {
    let (mx, mr) = (r.range(0.2, 0.8), r.range(0.08, 0.13));
    c.fill(Path::circle(mx, 0.18, mr), p.accent);
    if r.percent(50) {
        c.fill(Path::circle(mx + mr * 0.45, 0.18 - mr * 0.12, mr * 0.85), p.ground);
    }
    let rows = 3;
    for row in 0..rows {
        let near = row as f32 / (rows - 1) as f32;
        let y = 0.5 + 0.36 * near;
        c.fill(Path::rect(0.0, y, 1.0, 1.0), [p.second, p.main, p.second][row]);
        let trees = 5 - row;
        let size = 0.075 + 0.05 * near;
        let shift = if row % 2 == 0 { 0.5 } else { r.range(0.3, 0.7) };
        for i in 0..trees {
            let x = (i as f32 + shift) / trees as f32;
            let crown = y - size * 1.25;
            c.fill(Path::rect(x - size * 0.08, crown, size * 0.16, size * 1.45), p.ink);
            let (tone, shade) = if row == 1 { (p.second, p.ink) } else { (p.main, p.ink) };
            c.fill(Path::circle(x, crown, size), tone);
            // The side away from the moon.
            let turn = if x < mx { 0.25 } else { -0.25 };
            c.fill(Path::pie(x, crown, size, turn, turn + 0.5), shade);
            for _ in 0..3 {
                let (dx, dy) = (r.range(-0.55, 0.55) * size, r.range(-0.55, 0.55) * size);
                c.fill(Path::circle(x + dx, crown + dy, size * 0.1), p.accent);
            }
        }
    }
}

/// One large flower.
pub fn flower(c: &mut Canvas, p: &Palette, r: &mut Rng) {
    let (cx, cy) = (r.range(0.42, 0.58), r.range(0.36, 0.44));
    let petals = r.between(4, 8) * 2;
    let long = r.range(0.28, 0.33);
    if r.percent(60) {
        c.fill(Path::circle(cx, cy, long * 0.86), p.second);
    }
    let foot = (r.range(0.4, 0.6), 1.02);
    let bend = r.range(-0.08, 0.08);
    let stem = move |t: f32| (cx + (foot.0 - cx) * t + bend * (t * std::f32::consts::PI).sin(), cy + (foot.1 - cy) * t);
    c.fill(Path::ribbon(stem, |_| 0.011), p.ink);
    for (t, side) in [(0.55, 1.0), (0.72, -1.0)] {
        let from = stem(t);
        c.fill(Path::leaf(from, (from.0 + side * 0.27, from.1 - 0.13), 0.045), p.ink);
    }
    for i in 0..petals {
        let turn = i as f32 / petals as f32;
        let (length, colour) = if i % 2 == 0 { (long, p.main) } else { (long * 0.8, p.accent) };
        let bulge = length * 1.9 / petals as f32;
        c.fill(Path::leaf((cx, cy), (cx + length, cy), bulge).turned(cx, cy, turn), colour);
    }
    c.fill(Path::circle(cx, cy, 0.075), p.ink);
    c.fill(Path::ring(cx, cy, 0.05, 0.036), p.accent);
    c.fill(Path::circle(cx, cy, 0.016), p.ground);
}
