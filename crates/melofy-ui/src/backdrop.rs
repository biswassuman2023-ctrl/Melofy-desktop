//! The blurred cover behind the glass. It is made once for each song, on the worker; so frosted
//! glass costs nothing while the window is drawn.

use melofy_api::Theme;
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
/// Colours of the background from its upper left to its lower right corner.
pub type Ground = [[Colour; 3]; 3];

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
pub const DAWN: Ground = [
    [[255.0, 226.0, 212.0], [255.0, 196.0, 214.0], [255.0, 160.0, 200.0]],
    [[255.0, 206.0, 190.0], [250.0, 180.0, 214.0], [214.0, 176.0, 236.0]],
    [[150.0, 196.0, 214.0], [140.0, 178.0, 226.0], [132.0, 160.0, 226.0]],
];

/// The ground of a theme; `None` where the cover gives the colours.
pub fn ground(theme: Theme, own: &str) -> Option<Ground> {
    let colour = |rgb: u32| [rgb >> 16, rgb >> 8 & 255, rgb & 255].map(|part| part as f32);
    let [from, middle, to] = match theme {
        Theme::Cover => return None,
        Theme::Rose => [0xFE_E0E8, 0xF5_9BBD, 0xB8_487F].map(colour),
        Theme::Sunset => [0xFF_E0B0, 0xFF_9E80, 0xC0_507A].map(colour),
        Theme::Forest => [0xE6_F2C8, 0x8C_C9A0, 0x2F_7D6A].map(colour),
        Theme::Ocean => [0xD2_F0F5, 0x7F_C0E6, 0x3C_62B4].map(colour),
        Theme::Violet => [0xEC_DCFF, 0xB6_9AF0, 0x5E_4FB5].map(colour),
        Theme::Graphite => [0xE6_E8EC, 0xAA_B0BA, 0x56_5D6A].map(colour),
        Theme::Own => {
            let own = colour(own_colour(own)?);
            [mix(own, [255.0; 3], 0.7), own, mix(own, [0.0; 3], 0.35)]
        }
    };
    let along = |part: f32| {
        if part < 0.5 { mix(from, middle, part * 2.0) } else { mix(middle, to, part * 2.0 - 1.0) }
    };
    Some(std::array::from_fn(|y| std::array::from_fn(|x| along((x + y) as f32 / 4.0))))
}

/// `#336699`, also without the sign.
pub fn own_colour(text: &str) -> Option<u32> {
    let text = text.trim().trim_start_matches('#');
    (text.len() == 6).then(|| u32::from_str_radix(text, 16).ok()).flatten()
}

/// The strong colour of a theme by day, below white signs, and by night, below dark ones.
pub fn accents(ground: &Ground) -> [[u8; 3]; 2] {
    let push = |from: Colour, end: Colour, fits: &dyn Fn(f32) -> bool| {
        let steps = (0..=40).map(|step| mix(from, end, step as f32 / 40.0));
        steps.into_iter().find(|colour| fits(luminance(*colour))).unwrap_or(end).map(|part| part.round() as u8)
    };
    // White has a luminance of 1, so 0.125 makes a contrast of 6; the dark signs have 0.009.
    [push(ground[2][2], [0.0; 3], &|light| light <= 0.125), push(ground[1][1], [255.0; 3], &|light| light >= 0.36)]
}

fn shade(corners: &Ground, x: f32, y: f32) -> Colour {
    let (x, y) = (x * 2.0, y * 2.0);
    let (left, top) = ((x as usize).min(1), (y as usize).min(1));
    let (x, y) = (x - left as f32, y - top as f32);
    let row = |at: usize| mix(corners[at][left], corners[at][left + 1], x);
    mix(row(top), row(top + 1), y)
}

/// Without a cover, `ground` or else the dawn.
pub fn draw(cover: Option<&Picture>, ground: Option<&Ground>, light: bool) -> SharedPixelBuffer<Rgb8Pixel> {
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
                None => shade(ground.unwrap_or(&DAWN), x, y),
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
            let themes = [Theme::Rose, Theme::Sunset, Theme::Forest, Theme::Ocean, Theme::Violet, Theme::Graphite];
            let grounds = themes.map(|theme| ground(theme, ""));
            let own = ["#ffff00", "000000", "#0000FF", "#ffffff"].map(|colour| ground(Theme::Own, colour));
            for ground in grounds.iter().chain(&own).flatten() {
                let [day, night] = accents(ground).map(|colour| luminance(colour.map(f32::from)) + 0.05);
                assert!(1.05 / day >= 4.5 && night / 0.0585 >= 4.5, "{ground:?}");
            }
            let covers = covers.iter().map(|c| (Some(cover(c)), None)).chain([(None, None)]);
            for (colours, ground) in covers.chain(grounds.into_iter().chain(own).map(|ground| (None, ground))) {
                let picture = draw(colours.as_ref(), ground.as_ref(), light);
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
