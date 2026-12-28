//! Colour calculations: OKLab (published by Björn Ottosson, public domain formulas) for choosing,
//! WCAG 2 for checking.

use melofy_api::Rgb;

pub const LIGHT_TEXT: Rgb = Rgb(0xFF, 0xF0, 0xF6);
pub const DARK_TEXT: Rgb = Rgb(0x27, 0x0D, 0x20);

/// Colours paler than this keep their paleness and carry dark text. The rest is darkened, because
/// a mostly dark row of spines is calmer beside the Deep Plum background.
const PALE_LUMINANCE: f32 = 0.42;

/// Lightness, chroma, and hue in degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lch(pub f32, pub f32, pub f32);

pub const fn hex(value: u32) -> Rgb {
    Rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

fn to_linear(channel: u8) -> f32 {
    let c = f32::from(channel) / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn from_linear(c: f32) -> f32 {
    if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

/// Relative luminance as defined by WCAG 2.
pub fn luminance(c: Rgb) -> f32 {
    0.2126 * to_linear(c.0) + 0.7152 * to_linear(c.1) + 0.0722 * to_linear(c.2)
}

pub fn contrast(a: Rgb, b: Rgb) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

pub fn to_lch(c: Rgb) -> Lch {
    let (r, g, b) = (to_linear(c.0), to_linear(c.1), to_linear(c.2));
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    let a = 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s;
    let bb = 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s;
    let lightness = 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s;
    Lch(lightness, a.hypot(bb), bb.atan2(a).to_degrees().rem_euclid(360.0))
}

/// Colours that a display cannot show lose chroma until it can; lightness and hue stay.
pub fn from_lch(Lch(lightness, mut chroma, hue): Lch) -> Rgb {
    let (sin, cos) = hue.to_radians().sin_cos();
    loop {
        let (a, b) = (chroma * cos, chroma * sin);
        let l = (lightness + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
        let m = (lightness - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
        let s = (lightness - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
        let rgb = [
            4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
            -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
            -0.004_196_086 * l - 0.703_418_6 * m + 1.707_614_7 * s,
        ];
        if chroma < 0.005 || rgb.iter().all(|c| (-0.002..=1.002).contains(c)) {
            let [r, g, b] = rgb.map(|c| (from_linear(c.clamp(0.0, 1.0)) * 255.0).round() as u8);
            return Rgb(r, g, b);
        }
        chroma -= 0.004;
    }
}

const DARKEST_SPINE: f32 = 0.33;

/// The spine for a cover colour and the text colour on it. `target` is the wanted contrast; values
/// below 4.5 are not accepted.
pub fn spine(strongest: Rgb, target: f32) -> (Rgb, Rgb) {
    let target = target.max(4.6);
    let (text, step) = if luminance(strongest) > PALE_LUMINANCE { (DARK_TEXT, 0.01) } else { (LIGHT_TEXT, -0.01) };
    let mut lch = to_lch(strongest);
    let mut colour = strongest;
    if contrast(colour, text) < target {
        // At low lightness a full chroma looks like neon. The spines of the concept picture lie
        // between 0.06 and 0.16.
        lch.1 = (lch.1 * 0.85).min(0.13);
    }
    while contrast(colour, text) < target && (0.0..=1.0).contains(&lch.0) {
        lch.0 += step;
        colour = from_lch(lch);
    }
    // A black sleeve must not disappear into the dark background, whose lightness is 0.2.
    if lch.0 < DARKEST_SPINE {
        colour = from_lch(Lch(DARKEST_SPINE, lch.1, lch.2));
    }
    (colour, text)
}

/// A calm colour for something without a picture. The same name always gets the same one.
pub fn from_name(name: &str) -> Rgb {
    // FNV-1a, 32 bits: published constants, and enough to spread names over the circle.
    let hash = name.bytes().fold(0x811C_9DC5_u32, |hash, byte| (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193));
    from_lch(Lch(0.45, 0.09, (hash % 360) as f32))
}

/// The strongest colours of a picture, best first, always three. `pixels` are RGB; a picture of
/// about 48 by 48 is enough.
pub fn strongest(pixels: impl Iterator<Item = Rgb>) -> [Rgb; 3] {
    /// Twelve hues, as on the usual colour circle, and greys, whose hue means nothing.
    const HUES: usize = 12;
    /// Below this, the eye sees grey.
    const GREY: f32 = 0.035;
    // Weight, and sums of lightness and the two colour axes.
    let mut groups = [[0.0_f32; 4]; HUES + 1];
    for pixel in pixels {
        let Lch(lightness, chroma, hue) = to_lch(pixel);
        let group = if chroma < GREY { HUES } else { (hue / 360.0 * HUES as f32) as usize % HUES };
        // Colourful pixels count more: a small red sign on a grey wall is what people remember.
        let weight = 0.02 + chroma;
        let (sin, cos) = hue.to_radians().sin_cos();
        let sums = [1.0, lightness, chroma * cos, chroma * sin];
        groups[group].iter_mut().zip(sums).for_each(|(sum, value)| *sum += value * weight);
    }
    groups.sort_by(|a, b| b[0].total_cmp(&a[0]));
    let colour = |group: &[f32; 4]| {
        (group[0] > 0.0).then(|| {
            let [l, a, b] = [group[1], group[2], group[3]].map(|sum| sum / group[0]);
            from_lch(Lch(l, a.hypot(b), b.atan2(a).to_degrees().rem_euclid(360.0)))
        })
    };
    let first = colour(&groups[0]).unwrap_or(Rgb(0x42, 0x1C, 0x37));
    // Groups of less than a fiftieth are noise; then the first colour repeats, a little darker.
    let other = |at: usize, darker: f32| {
        colour(&groups[at]).filter(|_| groups[at][0] > groups[0][0] / 50.0).unwrap_or_else(|| {
            let Lch(l, c, h) = to_lch(first);
            from_lch(Lch(l * darker, c, h))
        })
    };
    [first, other(1, 0.8), other(2, 0.6)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_contrasts() {
        assert!((contrast(hex(0xFFFFFF), hex(0)) - 21.0).abs() < 0.01);
        // Values from the table in docs/creative-direction.md.
        assert!((contrast(LIGHT_TEXT, DARK_TEXT) - 16.4).abs() < 0.06);
        assert!((contrast(LIGHT_TEXT, hex(0x7B2857)) - 8.3).abs() < 0.06);
    }

    #[test]
    fn oklch_there_and_back() {
        for value in [0xE4572E, 0x0F4C5C, 0xF2E3CF, 0x5FA8A0, 0x808080, 0x010203] {
            let (a, b) = (hex(value), from_lch(to_lch(hex(value))));
            assert!(a.0.abs_diff(b.0) <= 1 && a.1.abs_diff(b.1) <= 1 && a.2.abs_diff(b.2) <= 1, "{a:?} {b:?}");
        }
    }

    #[test]
    fn a_black_sleeve_stays_visible() {
        for dark in [Rgb(0, 0, 0), Rgb(8, 4, 10), Rgb(30, 8, 20)] {
            let (spine, text) = spine(dark, 5.3);
            assert!(to_lch(spine).0 > 0.32 && contrast(spine, text) >= 5.3, "{spine:?}");
        }
    }

    #[test]
    fn a_small_strong_colour_beats_a_grey_wall() {
        let wall = std::iter::repeat_n(Rgb(120, 120, 122), 2000);
        let sign = std::iter::repeat_n(Rgb(200, 30, 40), 300);
        let [first, second, _] = strongest(wall.chain(sign));
        assert!(first.0 > 150 && first.1 < 80, "{first:?}");
        assert!(second.0.abs_diff(second.1) < 12, "{second:?}");
        // Nothing at all still gives colours.
        assert_eq!(strongest(std::iter::empty())[0], Rgb(0x42, 0x1C, 0x37));
    }

    #[test]
    fn every_colour_gets_a_readable_spine() {
        for r in (0..=255).step_by(15) {
            for g in (0..=255).step_by(15) {
                for b in (0..=255).step_by(15) {
                    let (back, text) = spine(Rgb(r, g, b), 4.5);
                    assert!(contrast(back, text) >= 4.5, "{r} {g} {b}");
                }
            }
        }
    }
}
