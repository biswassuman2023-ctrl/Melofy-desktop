//! Which album gets which design.

use super::palette::{Palette, SCHEMES};
use super::{Design, FAMILIES, HARBOUR};
use crate::rng::Rng;

/// Remembers the last designs, so that neighbours in the list look different.
pub struct Designer {
    families: [usize; 6],
    schemes: [usize; 5],
    dealt: usize,
}

impl Designer {
    pub fn new() -> Self {
        // Values that match no real family or scheme.
        Self { families: [usize::MAX; 6], schemes: [usize::MAX; 5], dealt: 0 }
    }

    /// A design given by hand.
    pub fn fixed(&mut self, family: u8, palette: Palette) -> Design {
        self.remember(usize::from(family), usize::MAX);
        Design { family, palette, seed: self.dealt as u64 }
    }

    pub fn next(&mut self, rng: &mut Rng) -> Design {
        let mut family = HARBOUR;
        while family == HARBOUR {
            family = unused(FAMILIES.len(), &self.families, rng);
        }
        let scheme = unused(SCHEMES.len(), &self.schemes, rng);
        self.remember(family, scheme);
        Design { family: family as u8, palette: Palette::from_scheme(scheme, rng), seed: rng.next() }
    }

    fn remember(&mut self, family: usize, scheme: usize) {
        self.families[self.dealt % self.families.len()] = family;
        self.schemes[self.dealt % self.schemes.len()] = scheme;
        self.dealt += 1;
    }
}

fn unused(count: usize, last: &[usize], rng: &mut Rng) -> usize {
    loop {
        let choice = rng.below(count);
        if !last.contains(&choice) {
            return choice;
        }
    }
}
