//! Where rows and tiles lie. Pure arithmetic, so that 50,000 rows cost the same as fifty.

use std::ops::Range;

/// Equal rows below a head, with one or more entries in each, and at most one row opened in place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    pub head: f32,
    pub row: f32,
    pub gap: f32,
    /// Number of entries.
    pub count: usize,
    /// Entries beside each other: one in a list.
    pub columns: usize,
    /// The opened row and the height it needs beyond a closed one.
    pub open: Option<(usize, f32)>,
}

impl Default for Geometry {
    fn default() -> Self {
        Self { head: 0.0, row: 0.0, gap: 0.0, count: 0, columns: 1, open: None }
    }
}

impl Geometry {
    pub fn row_of(&self, index: usize) -> usize {
        index / self.columns
    }

    fn rows(&self) -> usize {
        self.count.div_ceil(self.columns)
    }

    pub fn pitch(&self) -> f32 {
        self.row + self.gap
    }

    /// Without the opened row: the window adds that offset itself, because it is animated.
    pub fn base_y(&self, index: usize) -> f32 {
        // f64: 50,000 rows of 36 px are 1.8 million px, and rows must not drift apart.
        (self.head as f64 + self.row_of(index) as f64 * self.pitch() as f64) as f32
    }

    pub fn y(&self, index: usize) -> f32 {
        let extra = self.open.filter(|(open, _)| self.row_of(index) > *open).map_or(0.0, |(_, extra)| extra);
        self.base_y(index) + extra
    }

    pub fn height_of(&self, index: usize) -> f32 {
        self.row + self.open.filter(|(open, _)| self.row_of(index) == *open).map_or(0.0, |(_, extra)| extra)
    }

    /// Height of everything, with some air at the end.
    pub fn total(&self) -> f32 {
        if self.count == 0 {
            return self.head;
        }
        self.y(self.count - 1) + self.height_of(self.count - 1) + 24.0
    }

    /// Entries whose rows touch the view, with one row of reserve on both sides.
    pub fn visible(&self, scroll: f32, view: f32) -> Range<usize> {
        let extra = self.open.map_or(0.0, |(_, extra)| extra);
        // While neighbours move apart, a row may be anywhere between both of its places.
        let first = ((scroll - self.head - extra) / self.pitch()).floor() - 1.0;
        let last = ((scroll + view - self.head) / self.pitch()).ceil() + 1.0;
        let first = first.max(0.0) as usize;
        let last = (last.max(0.0) as usize).min(self.rows());
        first.min(last) * self.columns..(last * self.columns).min(self.count)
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
        Geometry { head: 0.0, row: 36.0, gap: 0.0, count: 50_000, ..Geometry::default() }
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
        let g = Geometry { head: 10.0, row: 40.0, gap: 3.0, count: 5, columns: 1, open: Some((1, 200.0)) };
        assert_eq!(g.y(1), 53.0);
        assert_eq!(g.y(2), 96.0 + 200.0);
        assert!(g.visible(250.0, 100.0).contains(&2));
    }

    #[test]
    fn tiles_share_a_row() {
        let g = Geometry { head: 0.0, row: 200.0, gap: 16.0, count: 10, columns: 4, open: Some((1, 300.0)) };
        assert_eq!((g.y(3), g.y(4), g.y(7), g.y(8)), (0.0, 216.0, 216.0, 732.0));
        assert_eq!(g.total(), 732.0 + 200.0 + 24.0);
        assert_eq!(g.visible(0.0, 100.0), 0..8);
        assert_eq!(g.visible(700.0, 500.0).end, 10);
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
