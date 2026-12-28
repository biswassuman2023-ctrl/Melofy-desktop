//! Colour fields behind the lyrics: a tiny picture, computed here and enlarged by the renderer.
//!
//! No rendering hook, because Slint issue 12030 reports that a hook makes each frame expensive.

use melofy_api::Rgb;
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

/// Enough for fields without any detail; one cell is about 20 px in the default window.
const WIDTH: usize = 64;
const HEIGHT: usize = 40;
const STAGE: [f32; 3] = [22.0, 7.0, 17.0];
/// The darkest text on the fields (`Tokens.unsung`) has a luminance of 0.34. For a contrast of
/// 4.5, the ground may have (0.34 + 0.05) / 4.5 - 0.05 = 0.036; a little is kept in reserve.
const MAX_LUMINANCE: f32 = 0.033;

fn linear(value: f32) -> f32 {
    let value = value / 255.0;
    if value <= 0.040_45 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
}

fn luminance(colour: [f32; 3]) -> f32 {
    0.2126 * linear(colour[0]) + 0.7152 * linear(colour[1]) + 0.0722 * linear(colour[2])
}

/// Darkens a cover colour until text can be read on it. The hue stays.
fn field_colour(Rgb(r, g, b): Rgb) -> [f32; 3] {
    let mut colour = [r as f32, g as f32, b as f32];
    while luminance(colour) > MAX_LUMINANCE {
        colour = colour.map(|part| part * 0.96);
    }
    colour
}

pub struct Atmosphere {
    fields: [[f32; 3]; 3],
    last: Vec<Rgba8Pixel>,
}

impl Atmosphere {
    pub fn new(fields: [Rgb; 3]) -> Self {
        Self { fields: fields.map(field_colour), last: Vec::new() }
    }

    /// The picture for a moment in seconds, or `None` if it looks like the last one.
    pub fn draw(&mut self, seconds: f32) -> Option<Image> {
        let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(WIDTH as u32, HEIGHT as u32);
        // Periods of 47, 61 and 83 seconds: slow enough to be felt rather than seen, and without
        // a common rhythm. The first field stays near the sleeve, the last one far from it.
        let turn = |period: f32, phase: f32| (seconds / period * std::f32::consts::TAU + phase).sin();
        let places = [
            (0.42 + 0.10 * turn(47.0, 0.0), 0.30 + 0.16 * turn(61.0, 1.0), 0.42),
            (0.92 + 0.10 * turn(61.0, 2.1), 0.18 + 0.18 * turn(83.0, 0.4), 0.38),
            (0.74 + 0.16 * turn(83.0, 4.0), 0.86 + 0.12 * turn(47.0, 2.6), 0.46),
        ];
        for (index, pixel) in buffer.make_mut_slice().iter_mut().enumerate() {
            let x = (index % WIDTH) as f32 / (WIDTH - 1) as f32;
            let y = (index / WIDTH) as f32 / (HEIGHT - 1) as f32;
            let mut colour = STAGE;
            for (field, (cx, cy, radius)) in self.fields.iter().zip(places) {
                let distance = ((x - cx).powi(2) + ((y - cy) * 0.7).powi(2)) / (radius * radius);
                let strength = (-1.8 * distance).exp();
                for (part, target) in colour.iter_mut().zip(field) {
                    *part += (target - *part) * strength;
                }
            }
            *pixel = Rgba8Pixel::new(colour[0].round() as u8, colour[1].round() as u8, colour[2].round() as u8, 255);
        }
        if self.last == buffer.as_slice() {
            return None;
        }
        self.last = buffer.as_slice().to_vec();
        Some(Image::from_rgba8(buffer))
    }
}

/// White and black specks of one brightness step: they hide the edges between two dark tones.
pub fn grain() -> Image {
    const SIDE: u32 = 128;
    let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(SIDE, SIDE);
    let mut state = 0x9E37_79B9_u32;
    for pixel in buffer.make_mut_slice() {
        // Xorshift: any even noise will do, and it must look the same on each start.
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        let value = if state & 1 == 0 { 0 } else { 255 };
        *pixel = Rgba8Pixel::new(value, value, value, if value == 0 { 6 } else { 2 });
    }
    Image::from_rgba8(buffer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_stays_readable_on_every_cover() {
        let unsung = luminance([0xBA as f32, 0x90 as f32, 0xA6 as f32]);
        for rgb in [Rgb(255, 255, 255), Rgb(255, 230, 0), Rgb(0, 255, 90), Rgb(40, 80, 255), Rgb(0, 0, 0)] {
            let mut air = Atmosphere::new([rgb; 3]);
            air.draw(12.0).expect("a first picture");
            let brightest =
                air.last.iter().map(|p| luminance([p.r as f32, p.g as f32, p.b as f32])).fold(0.0, f32::max);
            let contrast = (unsung + 0.05) / (brightest + 0.05);
            assert!(contrast >= 4.5, "{rgb:?}: {contrast}");
        }
    }

    #[test]
    fn a_still_picture_is_not_drawn_again() {
        let mut air = Atmosphere::new([Rgb(200, 80, 40); 3]);
        assert!(air.draw(3.0).is_some());
        assert!(air.draw(3.0).is_none());
    }
}
