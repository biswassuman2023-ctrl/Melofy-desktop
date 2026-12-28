//! A small anti-aliased polygon rasteriser.
//!
//! Shapes are flattened to edges. For each row of pixels, every edge adds the area it covers to a
//! line of numbers whose running sum is the coverage of each pixel. This gives exact areas instead
//! of samples, needs memory for one row only, and draws shapes of any form in one pass.
//!
//! Coordinates go from 0 to 1 over the cover, with y pointing down.

use std::f32::consts::TAU;

use melofy_api::Rgb;

pub type Point = (f32, f32);

/// One or more closed outlines. Outlines in opposite directions cut holes.
#[derive(Clone, Default)]
pub struct Path {
    outlines: Vec<Vec<Point>>,
}

/// Enough for circles at 4096 px: the error stays below a tenth of a pixel.
const CIRCLE_STEPS: usize = 192;
const CURVE_STEPS: usize = 32;

impl Path {
    pub fn polygon(points: &[Point]) -> Self {
        Self { outlines: vec![points.to_vec()] }
    }

    pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self::polygon(&[(x, y), (x + w, y), (x + w, y + h), (x, y + h)])
    }

    pub fn circle(cx: f32, cy: f32, r: f32) -> Self {
        Self::ellipse(cx, cy, r, r)
    }

    pub fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Self {
        let points = arc_points(cx, cy, rx, ry, 0.0, TAU, CIRCLE_STEPS).collect();
        Self { outlines: vec![points] }
    }

    pub fn ring(cx: f32, cy: f32, outer: f32, inner: f32) -> Self {
        let hole = arc_points(cx, cy, inner, inner, TAU, 0.0, CIRCLE_STEPS).collect();
        Self::circle(cx, cy, outer).and(Self { outlines: vec![hole] })
    }

    /// A slice of a disc between two angles, in turns, clockwise from the right.
    pub fn pie(cx: f32, cy: f32, r: f32, from: f32, to: f32) -> Self {
        let mut points = vec![(cx, cy)];
        points.extend(arc_points(cx, cy, r, r, from * TAU, to * TAU, CIRCLE_STEPS / 2));
        Self { outlines: vec![points] }
    }

    /// A door shape: straight sides with a half circle on top. `y` is the top, `bottom` the foot.
    pub fn arch(cx: f32, y: f32, half: f32, bottom: f32) -> Self {
        let mut points: Vec<Point> = arc_points(cx, y + half, half, half, TAU / 2.0, TAU, CIRCLE_STEPS / 2).collect();
        points.extend([(cx + half, bottom), (cx - half, bottom)]);
        Self { outlines: vec![points] }
    }

    pub fn round_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Self {
        let r = r.min(w / 2.0).min(h / 2.0);
        let mut points = Vec::with_capacity(CIRCLE_STEPS + 4);
        for (cx, cy, start) in [(x + w - r, y + r, 0.75), (x + w - r, y + h - r, 0.0), (x + r, y + h - r, 0.25), (x + r, y + r, 0.5)] {
            points.extend(arc_points(cx, cy, r, r, start * TAU, (start + 0.25) * TAU, CIRCLE_STEPS / 4));
        }
        Self { outlines: vec![points] }
    }

    /// A line of constant width with flat ends.
    pub fn line(a: Point, b: Point, width: f32) -> Self {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let scale = width / 2.0 / dx.hypot(dy).max(1e-6);
        let (nx, ny) = (-dy * scale, dx * scale);
        Self::polygon(&[(a.0 + nx, a.1 + ny), (b.0 + nx, b.1 + ny), (b.0 - nx, b.1 - ny), (a.0 - nx, a.1 - ny)])
    }

    /// The area between two curves over the whole width.
    pub fn band(top: impl Fn(f32) -> f32, bottom: impl Fn(f32) -> f32) -> Self {
        // Beyond both edges, so that no outline shows there.
        let x = |i: usize| -0.02 + 1.04 * i as f32 / CIRCLE_STEPS as f32;
        let mut points: Vec<Point> = (0..=CIRCLE_STEPS).map(|i| (x(i), top(x(i)))).collect();
        points.extend((0..=CIRCLE_STEPS).rev().map(|i| (x(i), bottom(x(i)))));
        Self { outlines: vec![points] }
    }

    /// A ribbon of changing width along a line of points.
    pub fn ribbon(centre: impl Fn(f32) -> Point, half: impl Fn(f32) -> f32) -> Self {
        let steps = CIRCLE_STEPS;
        let side = |i: usize, sign: f32| {
            let t = i as f32 / steps as f32;
            let (a, b) = (centre(t - 0.002), centre(t + 0.002));
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let scale = sign * half(t) / dx.hypot(dy).max(1e-6);
            let (x, y) = centre(t);
            (x - dy * scale, y + dx * scale)
        };
        let mut points: Vec<Point> = (0..=steps).map(|i| side(i, 1.0)).collect();
        points.extend((0..=steps).rev().map(|i| side(i, -1.0)));
        Self { outlines: vec![points] }
    }

    /// The pointed shape between two arcs, from `a` to `b`. `bulge` is its half width.
    pub fn leaf(a: Point, b: Point, bulge: f32) -> Self {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let at = |t: f32, sign: f32| {
            let out = sign * bulge * 4.0 * t * (1.0 - t) / dx.hypot(dy).max(1e-6);
            (a.0 + dx * t - dy * out, a.1 + dy * t + dx * out)
        };
        let mut points: Vec<Point> = (0..=CURVE_STEPS).map(|i| at(i as f32 / CURVE_STEPS as f32, 1.0)).collect();
        points.extend((0..=CURVE_STEPS).rev().map(|i| at(i as f32 / CURVE_STEPS as f32, -1.0)));
        Self { outlines: vec![points] }
    }

    pub fn and(mut self, other: Self) -> Self {
        self.outlines.extend(other.outlines);
        self
    }

    pub fn turned(mut self, cx: f32, cy: f32, turns: f32) -> Self {
        let (sin, cos) = (turns * TAU).sin_cos();
        for (x, y) in self.outlines.iter_mut().flatten() {
            let (dx, dy) = (*x - cx, *y - cy);
            (*x, *y) = (cx + dx * cos - dy * sin, cy + dx * sin + dy * cos);
        }
        self
    }
}

fn arc_points(cx: f32, cy: f32, rx: f32, ry: f32, from: f32, to: f32, steps: usize) -> impl Iterator<Item = Point> {
    (0..=steps).map(move |i| {
        let (sin, cos) = (from + (to - from) * i as f32 / steps as f32).sin_cos();
        (cx + rx * cos, cy + ry * sin)
    })
}

/// In pixels, from top to bottom.
struct Edge {
    top: f32,
    bottom: f32,
    x_at_top: f32,
    slope: f32,
    direction: f32,
}

pub struct Canvas {
    side: usize,
    pixels: Vec<u8>,
    /// Coverage of the clip shape, one byte per pixel, while one is set.
    clip: Option<Vec<u8>>,
}

impl Canvas {
    pub fn new(side: u32, ground: Rgb) -> Self {
        let side = side as usize;
        let pixels = [ground.0, ground.1, ground.2, 255].repeat(side * side);
        Self { side, pixels, clip: None }
    }

    pub fn into_pixels(self) -> Vec<u8> {
        self.pixels
    }

    pub fn fill(&mut self, path: Path, colour: Rgb) {
        let side = self.side;
        let (pixels, clip) = (&mut self.pixels, self.clip.as_deref());
        let solid = [colour.0, colour.1, colour.2, 255];
        rasterise(&path, side, |y, x, run| {
            let first = y * side + x;
            let target = pixels[first * 4..(first + run.len()) * 4].chunks_exact_mut(4);
            match (run, clip) {
                (Run::Even(_, part), None) if part > SOLID => target.for_each(|p| p.copy_from_slice(&solid)),
                (Run::Even(_, part), None) => target.for_each(|p| blend(p, colour, part)),
                (Run::Even(_, part), Some(mask)) => {
                    target.zip(&mask[first..]).for_each(|(p, m)| blend(p, colour, part * f32::from(*m) / 255.0));
                }
                (Run::Cells(parts), None) => target.zip(parts).for_each(|(p, part)| blend(p, colour, *part)),
                (Run::Cells(parts), Some(mask)) => {
                    let parts = parts.iter().zip(&mask[first..]);
                    target.zip(parts).for_each(|(p, (part, m))| blend(p, colour, part * f32::from(*m) / 255.0));
                }
            }
        });
    }

    /// Everything drawn by `draw` appears only inside `path`. Clips do not nest.
    pub fn inside(&mut self, path: &Path, draw: impl FnOnce(&mut Self)) {
        let side = self.side;
        let mut mask = vec![0u8; side * side];
        rasterise(path, side, |y, x, run| {
            let target = &mut mask[y * side + x..][..run.len()];
            let byte = |part: f32| (part * 255.0 + 0.5) as u8;
            match run {
                Run::Even(_, part) => target.fill(byte(part)),
                Run::Cells(parts) => target.iter_mut().zip(parts).for_each(|(m, part)| *m = byte(*part)),
            }
        });
        self.clip = Some(mask);
        draw(self);
        self.clip = None;
    }
}

/// Neighbouring pixels of one row.
#[derive(Clone, Copy)]
enum Run<'a> {
    /// Along an outline: a coverage for each pixel.
    Cells(&'a [f32]),
    /// Between outlines: a number of pixels with the same coverage. Most of a cover is this, and
    /// it is much cheaper.
    Even(usize, f32),
}

impl Run<'_> {
    fn len(&self) -> usize {
        match self {
            Run::Cells(parts) => parts.len(),
            Run::Even(count, _) => *count,
        }
    }
}

/// 1/512 away from full or no coverage: less than half a step of an 8 bit channel.
const SOLID: f32 = 0.998;
const NOTHING: f32 = 0.002;

fn blend(pixel: &mut [u8], colour: Rgb, part: f32) {
    if part > SOLID {
        pixel[..3].copy_from_slice(&[colour.0, colour.1, colour.2]);
    } else if part > NOTHING {
        for (channel, new) in pixel.iter_mut().zip([colour.0, colour.1, colour.2]) {
            let old = f32::from(*channel);
            *channel = (old + (f32::from(new) - old) * part + 0.5) as u8;
        }
    }
}

/// Calls `emit(y, first x, run)` for the covered parts of each row, from left to right.
fn rasterise(path: &Path, side: usize, mut emit: impl FnMut(usize, usize, Run)) {
    let edges = edges(path, side as f32);
    let Some(first) = edges.first() else { return };
    let last_row = edges.iter().fold(0.0f32, |low, e| low.max(e.bottom)).ceil() as usize;
    let mut sums = vec![0.0f32; side + 2];
    let mut active: Vec<&Edge> = Vec::new();
    // First and last changed cell of each edge in the current row.
    let mut touched: Vec<(usize, usize)> = Vec::new();
    let mut waiting = edges.iter().peekable();
    for y in first.top as usize..last_row.min(side) {
        let (row_top, row_bottom) = (y as f32, (y + 1) as f32);
        active.retain(|e| e.bottom > row_top);
        while let Some(edge) = waiting.next_if(|e| e.top < row_bottom) {
            active.push(edge);
        }
        touched.clear();
        for edge in &active {
            let (a, b) = (edge.top.max(row_top), edge.bottom.min(row_bottom));
            if b <= a {
                continue;
            }
            let x = |y: f32| (edge.x_at_top + (y - edge.top) * edge.slope).clamp(0.0, side as f32);
            let (xa, xb) = (x(a), x(b));
            touched.push(add_area(&mut sums, xa.min(xb), xa.max(xb), (b - a) * edge.direction));
        }
        touched.sort_unstable();
        // `x` is the first cell that is not done, `sum` the coverage that reaches it.
        let (mut x, mut sum) = (0, 0.0f32);
        for &(from, to) in &touched {
            let part = sum.abs().min(1.0);
            if from > x && part > NOTHING {
                emit(y, x, Run::Even(from.min(side) - x, part));
            }
            let from = from.max(x);
            if to < from {
                continue;
            }
            for value in &mut sums[from..=to] {
                sum += *value;
                *value = sum.abs().min(1.0);
            }
            if from < side {
                emit(y, from, Run::Cells(&sums[from..(to + 1).min(side)]));
            }
            sums[from..=to].fill(0.0);
            x = to + 1;
        }
    }
}

/// Adds an edge piece of height `h` that runs from `x0` to `x1` inside one row. Returns the first
/// and last changed cell.
fn add_area(sums: &mut [f32], x0: f32, x1: f32, h: f32) -> (usize, usize) {
    let first = x0 as usize;
    let last = x1 as usize;
    if first == last {
        // Within one pixel: the part to the right of the edge is covered there, all after it.
        let covered = 1.0 - ((x0 + x1) / 2.0 - first as f32);
        sums[first] += h * covered;
        sums[first + 1] += h * (1.0 - covered);
        return (first, first + 1);
    }
    let per_pixel = h / (x1 - x0);
    let mut before = 0.0;
    for cell in first..=last {
        // The edge crosses this pixel from `a` to `b`. What it covered further left covers this
        // pixel completely; the piece inside covers the area to its right.
        let (a, b) = (x0.max(cell as f32), x1.min((cell + 1) as f32));
        let covered = ((a - x0) + (b - a) * (1.0 - ((a + b) / 2.0 - cell as f32))) * per_pixel;
        sums[cell] += covered - before;
        before = covered;
    }
    sums[last + 1] += h - before;
    (first, last + 1)
}

fn edges(path: &Path, side: f32) -> Vec<Edge> {
    let mut edges = Vec::with_capacity(path.outlines.iter().map(Vec::len).sum());
    for outline in &path.outlines {
        for (i, a) in outline.iter().enumerate() {
            let b = &outline[(i + 1) % outline.len()];
            let (direction, upper, lower) = if a.1 < b.1 { (1.0, a, b) } else { (-1.0, b, a) };
            let (top, bottom) = (upper.1 * side, lower.1 * side);
            if bottom - top < 1e-4 || bottom <= 0.0 || top >= side {
                continue;
            }
            let slope = (lower.0 - upper.0) * side / (bottom - top);
            let hidden = (0.0 - top).max(0.0);
            edges.push(Edge {
                top: top + hidden,
                bottom,
                x_at_top: upper.0 * side + hidden * slope,
                slope,
                direction,
            });
        }
    }
    edges.sort_by(|a, b| a.top.total_cmp(&b.top));
    edges
}
