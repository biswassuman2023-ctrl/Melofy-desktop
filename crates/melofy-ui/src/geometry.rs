//! Where rows lie. Pure arithmetic, so that 50,000 rows cost the same as fifty.

use std::ops::Range;

/// A list of equal rows below a head, with at most one row opened in place.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Geometry {
    pub head: f32,
    pub row: f32,
    pub gap: f32,
    pub count: usize,
    /// Index of the opened row and the height it needs beyond a closed one.
    pub open: Option<(usize, f32)>,
}

impl Geometry {
    pub fn pitch(&self) -> f32 {
        self.row + self.gap
    }

    /// Without the opened row: the window adds that offset itself, because it is animated.
    pub fn base_y(&self, index: usize) -> f32 {
        // f64: 50,000 rows of 36 px are 1.8 million px, and rows must not drift apart.
        (self.head as f64 + index as f64 * self.pitch() as f64) as f32
    }

    pub fn y(&self, index: usize) -> f32 {
        let extra = self.open.filter(|(open, _)| index > *open).map_or(0.0, |(_, extra)| extra);
        self.base_y(index) + extra
    }

    pub fn height_of(&self, index: usize) -> f32 {
        self.row + self.open.filter(|(open, _)| index == *open).map_or(0.0, |(_, extra)| extra)
    }

    /// Height of everything, with some air at the end.
    pub fn total(&self) -> f32 {
        if self.count == 0 {
            return self.head;
        }
        self.y(self.count - 1) + self.height_of(self.count - 1) + 24.0
    }

    /// Rows that touch the view, with one row of reserve on both sides.
    pub fn visible(&self, scroll: f32, view: f32) -> Range<usize> {
        let extra = self.open.map_or(0.0, |(_, extra)| extra);
        // While neighbours move apart, a row may be anywhere between both of its places.
        let first = ((scroll - self.head - extra) / self.pitch()).floor() - 1.0;
        let last = ((scroll + view - self.head) / self.pitch()).ceil() + 1.0;
        let first = first.max(0.0) as usize;
        let last = (last.max(0.0) as usize).min(self.count);
        first.min(last)..last
    }

    pub fn max_scroll(&self, view: f32) -> f32 {
        (self.total() - view).max(0.0)
    }

    /// The smallest scroll movement that shows the span completely; its top wins if it is too tall.
    pub fn reveal(&self, scroll: f32, view: f32, top: f32, height: f32) -> f32 {
        let margin = self.gap.max(4.0);
        let mut to = scroll;
        if top + height + margin > to + view {
            to = top + height + margin - view;
        }
        if top - margin < to {
            to = top - margin;
        }
        to.clamp(0.0, self.max_scroll(view))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn songs() -> Geometry {
        Geometry { head: 0.0, row: 36.0, gap: 0.0, count: 50_000, open: None }
    }

    #[test]
    fn last_row_is_exact() {
        assert_eq!(songs().y(49_999), 49_999.0 * 36.0);
        assert_eq!(songs().total(), 1_800_024.0);
    }

    #[test]
    fn only_a_screen_of_rows_is_asked_for() {
        let rows = songs().visible(900_000.0, 700.0);
        assert!(rows.contains(&25_000) && rows.len() < 25, "{rows:?}");
    }

    #[test]
    fn an_open_row_moves_what_follows() {
        let g = Geometry { head: 10.0, row: 40.0, gap: 3.0, count: 5, open: Some((1, 200.0)) };
        assert_eq!(g.y(1), 53.0);
        assert_eq!(g.y(2), 96.0 + 200.0);
        assert!(g.visible(250.0, 100.0).contains(&2));
    }

    #[test]
    fn reveal_stays_inside() {
        let g = songs();
        assert_eq!(g.reveal(0.0, 700.0, g.y(49_999), 36.0), g.max_scroll(700.0).min(1_800_000.0 + 4.0 - 700.0));
        assert_eq!(g.reveal(500.0, 700.0, 0.0, 36.0), 0.0);
        assert_eq!(g.reveal(500.0, 700.0, 600.0, 36.0), 500.0);
    }

    #[test]
    fn empty_lists_do_not_panic() {
        let g = Geometry { count: 0, ..songs() };
        assert_eq!(g.visible(0.0, 700.0), 0..0);
        assert_eq!(g.total(), 0.0);
    }
}
