//! Generated covers: flat, poster-like drawings, calculated anew at every size.

mod canvas;
mod designer;
mod nature;
mod objects;
pub mod palette;
mod patterns;

use std::sync::Arc;

use melofy_api::Cover;

use crate::rng::Rng;
use canvas::Canvas;
pub use designer::Designer;
use palette::{LOW_TIDE, Palette};

/// Larger covers are of no use on a screen and would cost more than 64 MB.
const MAX_SIDE: u32 = 4096;

type Draw = fn(&mut Canvas, &Palette, &mut Rng);

/// The numbers in `featured.rs` point into this list.
const FAMILIES: [Draw; 24] = [
    objects::lanterns,
    nature::harbour,
    objects::tower,
    nature::peaks,
    objects::bolts,
    objects::windows,
    nature::road,
    objects::window_seat,
    patterns::crystals,
    patterns::rays,
    patterns::scallops,
    nature::orchard,
    patterns::arches,
    patterns::tiles,
    patterns::overlaps,
    patterns::split_disc,
    patterns::tunnel,
    patterns::moons,
    nature::flower,
    nature::sea,
    patterns::dots,
    patterns::streams,
    objects::pipes,
    objects::still_life,
];

/// Reserved for Low Tide Radio.
const HARBOUR: usize = 1;

/// What is needed to draw a cover again at any size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Design {
    pub family: u8,
    pub palette: Palette,
    pub seed: u64,
}

pub fn draw(design: &Design, side: u32) -> Option<Cover> {
    if side == 0 || side > MAX_SIDE {
        return None;
    }
    let draw = FAMILIES.get(usize::from(design.family))?;
    let mut canvas = Canvas::new(side, design.palette.ground);
    draw(&mut canvas, &design.palette, &mut Rng::new(design.seed));
    let [first, second, third, ..] = if design.palette == LOW_TIDE {
        // Its accent repeats the main colour; the sea belongs to the atmosphere.
        [LOW_TIDE.main, LOW_TIDE.ink, LOW_TIDE.second, LOW_TIDE.ground, LOW_TIDE.accent]
    } else {
        design.palette.by_strength()
    };
    Some(Cover { side, rgba: Arc::from(canvas.into_pixels()), fields: [first, second, third] })
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::palette::SCHEMES;
    use super::*;

    fn designs() -> impl Iterator<Item = Design> {
        (0..FAMILIES.len() * 6).map(|i| {
            let mut rng = Rng::new(i as u64);
            Design {
                family: (i % FAMILIES.len()) as u8,
                palette: Palette::from_scheme(i * 7 % SCHEMES.len(), &mut rng),
                seed: i as u64,
            }
        })
    }

    #[test]
    fn every_family_draws_at_every_size() {
        for design in designs() {
            for side in [1, 2, 3, 17, 88] {
                let cover = draw(&design, side).unwrap();
                assert_eq!(cover.rgba.len(), (side * side * 4) as usize);
                assert!(cover.rgba.chunks_exact(4).all(|p| p[3] == 255));
            }
            assert_eq!(draw(&design, 88).unwrap().rgba, draw(&design, 88).unwrap().rgba);
        }
        let design = designs().next().unwrap();
        assert!(draw(&design, 0).is_none() && draw(&design, MAX_SIDE + 1).is_none());
        assert!(draw(&Design { family: 200, ..design }, 10).is_none());
    }

    /// Points of the prescribed drawing, read off the numbers in cover.svg.
    #[test]
    fn low_tide_radio_matches_its_drawing() {
        let cover = draw(&Design { family: HARBOUR as u8, palette: LOW_TIDE, seed: 0 }, 600).unwrap();
        let at = |x: usize, y: usize| {
            let i = (y * 600 + x) * 4;
            (u32::from(cover.rgba[i]) << 16) | (u32::from(cover.rgba[i + 1]) << 8) | u32::from(cover.rgba[i + 2])
        };
        let (cream, orange, teal, sea) = (0xF2E3CF, 0xE4572E, 0x5FA8A0, 0x0F4C5C);
        for (x, y, colour) in [
            (5, 5, cream),
            (380, 250, orange),
            (380, 228, cream),
            (380, 164, cream),
            (380, 110, orange),
            (380, 95, cream),
            (96, 200, sea),
            (150, 136, sea),
            (170, 136, cream),
            (300, 340, sea),
            (75, 363, cream),
            (75, 372, sea),
            (225, 390, cream),
            (75, 425, teal),
            (225, 452, teal),
            (75, 500, orange),
            (225, 530, orange),
            (300, 595, sea),
        ] {
            assert_eq!(at(x, y), colour, "at {x}, {y}");
        }
    }

    /// `cargo test --release -p melofy-demo -- --ignored --nocapture time_per_family`
    #[test]
    #[ignore = "prints times"]
    fn time_per_family() {
        for family in 0..FAMILIES.len() {
            let mut slowest = 0.0f64;
            for design in designs().filter(|d| usize::from(d.family) == family) {
                let runs = (0..5).map(|_| {
                    let start = Instant::now();
                    std::hint::black_box(draw(&design, 1000));
                    start.elapsed().as_secs_f64() * 1000.0
                });
                slowest = slowest.max(runs.fold(f64::MAX, f64::min));
            }
            println!("family {family:2}: {slowest:6.2} ms");
        }
    }
}
