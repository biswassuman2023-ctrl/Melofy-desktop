//! Colour schemes of the covers.
//!
//! Each scheme is written in OKLCH, so that lightness steps look even and a scheme can be turned a
//! little for each album without losing its harmony. The values were chosen by eye on contact
//! sheets of the finished covers.

use melofy_api::Rgb;

use crate::color::{Lch, from_lch, hex, luminance, to_lch};
use crate::rng::Rng;

/// Five colours with fixed roles. All others stand out from `ground`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub ground: Rgb,
    pub main: Rgb,
    pub second: Rgb,
    pub accent: Rgb,
    /// The strongest contrast to the ground.
    pub ink: Rgb,
}

/// ground, main, second, accent, ink; each as lightness, chroma, hue.
type Scheme = [(f32, f32, f32); 5];

pub const SCHEMES: &[Scheme] = &[
    // Paper grounds: printed colours on warm or cool white.
    [(0.92, 0.035, 80.), (0.63, 0.19, 36.), (0.68, 0.08, 188.), (0.82, 0.14, 82.), (0.38, 0.06, 212.)],
    [(0.93, 0.025, 95.), (0.52, 0.12, 150.), (0.80, 0.13, 118.), (0.72, 0.16, 58.), (0.29, 0.05, 160.)],
    [(0.91, 0.03, 20.), (0.54, 0.19, 12.), (0.80, 0.09, 18.), (0.45, 0.09, 330.), (0.27, 0.07, 350.)],
    [(0.94, 0.02, 230.), (0.50, 0.15, 258.), (0.78, 0.09, 232.), (0.73, 0.17, 45.), (0.27, 0.06, 265.)],
    [(0.92, 0.04, 90.), (0.50, 0.13, 312.), (0.76, 0.09, 55.), (0.60, 0.10, 165.), (0.28, 0.06, 320.)],
    [(0.90, 0.045, 70.), (0.55, 0.15, 28.), (0.77, 0.12, 72.), (0.50, 0.08, 220.), (0.30, 0.05, 40.)],
    [(0.93, 0.03, 160.), (0.55, 0.10, 178.), (0.83, 0.08, 165.), (0.70, 0.17, 25.), (0.29, 0.05, 200.)],
    [(0.92, 0.03, 300.), (0.53, 0.17, 292.), (0.80, 0.08, 310.), (0.80, 0.14, 88.), (0.27, 0.08, 288.)],
    [(0.91, 0.05, 98.), (0.60, 0.12, 112.), (0.78, 0.13, 90.), (0.52, 0.17, 30.), (0.31, 0.05, 125.)],
    [(0.93, 0.02, 60.), (0.42, 0.07, 45.), (0.72, 0.09, 62.), (0.60, 0.11, 200.), (0.25, 0.04, 40.)],
    [(0.94, 0.02, 10.), (0.67, 0.17, 2.), (0.85, 0.07, 350.), (0.55, 0.09, 175.), (0.30, 0.06, 280.)],
    [(0.92, 0.03, 85.), (0.47, 0.11, 240.), (0.70, 0.10, 205.), (0.65, 0.19, 32.), (0.26, 0.06, 250.)],
    // Night grounds: light and colour on dark.
    [(0.27, 0.06, 268.), (0.72, 0.15, 50.), (0.52, 0.10, 262.), (0.87, 0.10, 88.), (0.93, 0.03, 80.)],
    [(0.26, 0.05, 165.), (0.66, 0.13, 155.), (0.45, 0.08, 172.), (0.84, 0.14, 95.), (0.94, 0.03, 110.)],
    [(0.27, 0.08, 318.), (0.66, 0.19, 345.), (0.48, 0.13, 312.), (0.83, 0.11, 62.), (0.93, 0.03, 340.)],
    [(0.25, 0.05, 230.), (0.70, 0.11, 200.), (0.47, 0.08, 225.), (0.72, 0.17, 38.), (0.93, 0.03, 200.)],
    [(0.27, 0.07, 22.), (0.62, 0.19, 28.), (0.46, 0.13, 20.), (0.82, 0.14, 78.), (0.93, 0.03, 60.)],
    [(0.28, 0.08, 285.), (0.63, 0.16, 285.), (0.48, 0.12, 290.), (0.78, 0.14, 20.), (0.93, 0.03, 290.)],
    [(0.27, 0.03, 60.), (0.76, 0.14, 75.), (0.50, 0.08, 60.), (0.62, 0.17, 35.), (0.93, 0.04, 90.)],
    [(0.26, 0.05, 210.), (0.75, 0.12, 170.), (0.46, 0.07, 215.), (0.80, 0.11, 350.), (0.94, 0.02, 180.)],
    // Flooded grounds: one strong colour over the whole sheet.
    [(0.60, 0.18, 35.), (0.93, 0.04, 85.), (0.47, 0.14, 28.), (0.80, 0.14, 80.), (0.27, 0.06, 20.)],
    [(0.47, 0.13, 255.), (0.92, 0.03, 90.), (0.64, 0.12, 245.), (0.78, 0.15, 62.), (0.23, 0.06, 262.)],
    [(0.50, 0.10, 165.), (0.93, 0.04, 100.), (0.66, 0.10, 160.), (0.79, 0.14, 75.), (0.24, 0.05, 170.)],
    [(0.83, 0.15, 88.), (0.52, 0.18, 30.), (0.71, 0.15, 62.), (0.95, 0.03, 95.), (0.29, 0.06, 265.)],
    [(0.52, 0.17, 5.), (0.93, 0.03, 60.), (0.69, 0.14, 12.), (0.84, 0.11, 80.), (0.25, 0.07, 350.)],
    [(0.47, 0.13, 305.), (0.92, 0.04, 330.), (0.64, 0.12, 310.), (0.82, 0.13, 85.), (0.24, 0.07, 300.)],
    [(0.72, 0.09, 195.), (0.55, 0.17, 28.), (0.86, 0.05, 195.), (0.94, 0.04, 90.), (0.29, 0.05, 220.)],
    [(0.80, 0.09, 10.), (0.50, 0.16, 15.), (0.68, 0.13, 20.), (0.94, 0.03, 60.), (0.30, 0.08, 340.)],
    [(0.55, 0.10, 118.), (0.93, 0.05, 105.), (0.69, 0.11, 112.), (0.70, 0.17, 45.), (0.27, 0.05, 130.)],
];

impl Palette {
    pub fn from_scheme(index: usize, rng: &mut Rng) -> Self {
        // Turned by up to 9 degrees: different spines, but every scheme stays itself.
        let (turn, lift) = (rng.range(-9.0, 9.0), rng.range(-0.02, 0.02));
        let [ground, main, second, accent, ink] =
            SCHEMES[index % SCHEMES.len()].map(|(l, c, h)| from_lch(Lch(l + lift, c, h + turn)));
        Self { ground, main, second, accent, ink }
    }

    pub const fn from_hex([ground, main, second, accent, ink]: [u32; 5]) -> Self {
        Self { ground: hex(ground), main: hex(main), second: hex(second), accent: hex(accent), ink: hex(ink) }
    }

    /// The lightest colour, moved most of the way to white.
    pub fn whitest(&self) -> Rgb {
        let lightest = if luminance(self.ground) > luminance(self.ink) { self.ground } else { self.ink };
        let Lch(l, c, h) = to_lch(lightest);
        from_lch(Lch(l + (1.0 - l) * 0.8, c * 0.4, h))
    }

    /// The colours from strong to weak. Strength is chroma, weighted by how much of a cover the
    /// role usually fills.
    pub fn by_strength(&self) -> [Rgb; 5] {
        let mut rated =
            [(self.ground, 1.15), (self.main, 1.0), (self.second, 0.75), (self.accent, 0.55), (self.ink, 0.6)]
                .map(|(colour, share)| (to_lch(colour).1 * share, colour));
        rated.sort_by(|a, b| b.0.total_cmp(&a.0));
        rated.map(|(_, colour)| colour)
    }
}

/// Low Tide Radio, from docs/concept/cover.svg.
pub const LOW_TIDE: Palette = Palette::from_hex([0xF2E3CF, 0xE4572E, 0x5FA8A0, 0xE4572E, 0x0F4C5C]);
