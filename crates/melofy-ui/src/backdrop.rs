//! The blurred cover behind the glass. It is made once for each song, on the worker; so frosted
//! glass costs nothing while the window is drawn.

#[cfg(test)]
use slint::Color;
use slint::{Rgb8Pixel, SharedPixelBuffer};

use crate::art::Picture;

const WIDTH: usize = 160;
const HEIGHT: usize = 100;
/// The finished picture is this much larger and softly enlarged, because the software renderer
/// stretches it to the window without smoothing. Its pixels are then too much alike to be seen.
const LARGER: usize = 4;
/// Three passes of this radius come close to a soft round blur.
const RADIUS: usize = 7;
/// How much stronger the colours are than in the cover, since the glass takes some away.
const VIVID: f32 = 1.5;

/// The glass where it is thinnest (`glass-bottom` by day, `glass-top` by night): its colour and
/// strength. src/design.rs compares them with the tokens.
pub const GLASS_DAY: ([f32; 3], f32) = ([255.0; 3], 0.52);
pub const GLASS_NIGHT: ([f32; 3], f32) = ([26.0, 24.0, 36.0], 0.478);
/// The quiet text (`muted`) needs a contrast of 4.5 on the glass. By day its luminance is 0.058, so
/// the ground needs (0.058 + 0.05) * 4.5 - 0.05 = 0.437; by night 0.70, so the ground may have
/// (0.70 + 0.05) / 4.5 - 0.05 = 0.117, and less because chosen rows are lighter.
const DARKEST_DAY: f32 = 0.45;
const BRIGHTEST_NIGHT: f32 = 0.058;

type Colour = [f32; 3];

fn linear(value: f32) -> f32 {
    let value = value / 255.0;
    if value <= 0.040_45 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
}

fn luminance(colour: Colour) -> f32 {
    0.2126 * linear(colour[0]) + 0.7152 * linear(colour[1]) + 0.0722 * linear(colour[2])
}

/// Contrast between two colours, 1 to 21, as in WCAG 2.
#[cfg(test)]
pub fn contrast(a: Color, b: Color) -> f32 {
    let light = |c: Color| luminance([c.red(), c.green(), c.blue()].map(f32::from)) + 0.05;
    let (a, b) = (light(a), light(b));
    if a > b { a / b } else { b / a }
}

fn mix(from: Colour, to: Colour, part: f32) -> Colour {
    std::array::from_fn(|at| from[at] + (to[at] - from[at]) * part)
}

/// Lightens or darkens a colour until text can be read on the glass above it. The hue stays.
fn readable(colour: Colour, light: bool) -> Colour {
    let ((glass, strength), end) = if light { (GLASS_DAY, [255.0; 3]) } else { (GLASS_NIGHT, [0.0; 3]) };
    let fits = |part: f32| {
        let seen = luminance(mix(mix(colour, end, part), glass, strength));
        if light { seen >= DARKEST_DAY } else { seen <= BRIGHTEST_NIGHT }
    };
    if fits(0.0) {
        return colour;
    }
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..7 {
        let middle = (low + high) / 2.0;
        if fits(middle) { high = middle } else { low = middle }
    }
    mix(colour, end, high)
}

/// Without a cover: the colours of the logo at dawn.
fn dawn(x: f32, y: f32) -> Colour {
    const CORNERS: [[Colour; 3]; 3] = [
        [[255.0, 226.0, 212.0], [255.0, 196.0, 214.0], [255.0, 160.0, 200.0]],
        [[255.0, 206.0, 190.0], [250.0, 180.0, 214.0], [214.0, 176.0, 236.0]],
        [[150.0, 196.0, 214.0], [140.0, 178.0, 226.0], [132.0, 160.0, 226.0]],
    ];
    let (x, y) = (x * 2.0, y * 2.0);
    let (left, top) = ((x as usize).min(1), (y as usize).min(1));
    let (x, y) = (x - left as f32, y - top as f32);
    let row = |at: usize| mix(CORNERS[at][left], CORNERS[at][left + 1], x);
    mix(row(top), row(top + 1), y)
}

pub fn draw(cover: Option<&Picture>, light: bool) -> SharedPixelBuffer<Rgb8Pixel> {
    let mut field: Vec<Colour> = Vec::with_capacity(WIDTH * HEIGHT);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let (x, y) = ((x as f32 + 0.5) / WIDTH as f32, (y as f32 + 0.5) / HEIGHT as f32);
            field.push(match cover {
                // The middle of the cover fills the width; a little of its top and foot is cut.
                Some(cover) => {
                    let (width, height) = (cover.width() as f32, cover.height() as f32);
                    let y = 0.5 + (y - 0.5) * 0.8;
                    let pixel = cover.as_slice()[(y * height) as usize * cover.width() as usize + (x * width) as usize];
                    [pixel.r, pixel.g, pixel.b].map(f32::from)
                }
                None => dawn(x, y),
            });
        }
    }
    if cover.is_some() {
        for _ in 0..3 {
            field = blur(&field, WIDTH, HEIGHT);
            field = blur(&field, HEIGHT, WIDTH);
        }
    }
    for colour in &mut field {
        let grey = 0.299 * colour[0] + 0.587 * colour[1] + 0.114 * colour[2];
        let vivid = if cover.is_some() { VIVID } else { 1.0 };
        *colour = readable(colour.map(|part| (grey + (part - grey) * vivid).clamp(0.0, 255.0)), light);
    }
    enlarge(&field)
}

fn enlarge(field: &[Colour]) -> SharedPixelBuffer<Rgb8Pixel> {
    // The two neighbours of a new line, and how much the second one counts.
    let place = |at: usize, size: usize| {
        let at = ((at as f32 + 0.5) / LARGER as f32 - 0.5).clamp(0.0, size as f32 - 1.0);
        (at as usize, (at as usize + 1).min(size - 1), at.fract())
    };
    let columns: Vec<_> = (0..WIDTH * LARGER).map(|x| place(x, WIDTH)).collect();
    let mut buffer = SharedPixelBuffer::<Rgb8Pixel>::new((WIDTH * LARGER) as u32, (HEIGHT * LARGER) as u32);
    for (y, line) in buffer.make_mut_slice().chunks_exact_mut(WIDTH * LARGER).enumerate() {
        let (top, foot, down) = place(y, HEIGHT);
        let row: [Colour; WIDTH] = std::array::from_fn(|x| mix(field[top * WIDTH + x], field[foot * WIDTH + x], down));
        for (pixel, (left, right, along)) in line.iter_mut().zip(&columns) {
            let [r, g, b] = mix(row[*left], row[*right], *along).map(|part| part.round() as u8);
            *pixel = Rgb8Pixel::new(r, g, b);
        }
    }
    buffer
}

/// Blurs along the rows and returns the picture with rows and columns exchanged, so that the second
/// call blurs along the columns and turns it back.
fn blur(from: &[Colour], width: usize, height: usize) -> Vec<Colour> {
    let mut to = vec![[0.0; 3]; from.len()];
    let count = (2 * RADIUS + 1) as f32;
    for (y, row) in from.chunks_exact(width).enumerate() {
        let at = |x: isize| row[x.clamp(0, width as isize - 1) as usize];
        let mut sum = [0.0_f32; 3];
        for x in -(RADIUS as isize)..=RADIUS as isize {
            sum = std::array::from_fn(|part| sum[part] + at(x)[part]);
        }
        for x in 0..width {
            to[x * height + y] = sum.map(|part| part / count);
            let (new, old) = (at((x + RADIUS + 1) as isize), at(x as isize - RADIUS as isize));
            sum = std::array::from_fn(|part| sum[part] + new[part] - old[part]);
        }
    }
    to
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cover(colours: &[[u8; 3]]) -> Picture {
        let mut picture = Picture::new(60, 60);
        for (at, pixel) in picture.make_mut_slice().iter_mut().enumerate() {
            let [r, g, b] = colours[at / 7 % colours.len()];
            *pixel = slint::Rgba8Pixel::new(r, g, b, 255);
        }
        picture
    }

    #[test]
    fn text_stays_readable_on_every_cover() {
        let covers: [&[[u8; 3]]; 7] = [
            &[[0, 0, 0]],
            &[[255, 255, 255]],
            &[[255, 230, 0]],
            &[[0, 255, 90]],
            &[[30, 40, 255]],
            &[[0, 0, 0], [255, 255, 255]],
            &[[255, 0, 0], [0, 0, 80], [0, 90, 80]],
        ];
        for (light, (glass, strength), text) in
            [(true, GLASS_DAY, [69.0, 67.0, 79.0]), (false, GLASS_NIGHT, [220.0, 218.0, 228.0])]
        {
            for colours in covers.iter().map(|c| Some(cover(c))).chain([None]) {
                let picture = draw(colours.as_ref(), light);
                for pixel in picture.as_slice() {
                    let ground = luminance(mix([pixel.r, pixel.g, pixel.b].map(f32::from), glass, strength)) + 0.05;
                    let text = luminance(text) + 0.05;
                    let found = if ground > text { ground / text } else { text / ground };
                    assert!(found >= 4.5, "light {light}: {pixel:?} {found}");
                }
            }
        }
    }

    #[test]
    fn the_blur_keeps_the_brightness() {
        let mut field = vec![[0.0; 3]; WIDTH * HEIGHT];
        field[HEIGHT / 2 * WIDTH + WIDTH / 2] = [1000.0; 3];
        let field = blur(&blur(&field, WIDTH, HEIGHT), HEIGHT, WIDTH);
        assert!((field.iter().map(|colour| colour[0]).sum::<f32>() - 1000.0).abs() < 1.0);
        assert!(field[HEIGHT / 2 * WIDTH + WIDTH / 2 + RADIUS][0] > 0.0);
        assert_eq!(field[0][0], 0.0);
    }
}
