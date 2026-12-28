//! The columns of the song table: which ones there is room for, and where they stand.

use melofy_api::SongColumns;

use crate::Columns;
use crate::app::App;

const GAP: f32 = 18.0;
const END: f32 = 12.0;
const TIME: f32 = 58.0;
/// The mark of the song that plays needs its place even without numbers.
pub const TITLE: f32 = 44.0;
const YEAR: f32 = 44.0;
/// Below this width of the list, the album and the year give their room to the title.
const NARROW: f32 = 592.0;

pub fn columns(wanted: SongColumns, width: f32) -> Columns {
    let narrow = width < NARROW;
    let (album, year) = (wanted.album && !narrow, wanted.year && !narrow);
    let mut right = width - END;
    let mut fixed = |shown: bool, wide: f32| {
        if !shown {
            return (0.0, 0.0);
        }
        right -= wide;
        let at = right;
        right -= GAP;
        (at, wide)
    };
    let (time_x, time_w) = fixed(wanted.time, TIME);
    let (year_x, year_w) = fixed(year, YEAR);
    let unit = (right - TITLE - if album { GAP } else { 0.0 }).max(0.0) / if album { 9.0 } else { 5.0 };
    let title_w = (5.0 * unit).floor();
    Columns {
        number: wanted.number,
        title_x: TITLE,
        title_w,
        album_x: TITLE + title_w + GAP,
        album_w: if album { (4.0 * unit).floor() } else { 0.0 },
        year_x,
        year_w,
        time_x,
        time_w,
    }
}

impl App {
    pub fn show_columns(&self) {
        let width = self.collection.borrow().view.0;
        self.ui().set_columns(columns(self.settings.borrow().song_columns, width));
        self.show_rows(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_never_overlap() {
        for bits in 0..16 {
            let on = |bit: u32| bits >> bit & 1 == 1;
            let wanted = SongColumns { number: on(0), album: on(1), year: on(2), time: on(3) };
            for width in [380.0, 432.0, 591.0, 592.0, 755.0, 1400.0] {
                let c = columns(wanted, width);
                let mut end = 0.0;
                for (x, w) in
                    [(c.title_x, c.title_w), (c.album_x, c.album_w), (c.year_x, c.year_w), (c.time_x, c.time_w)]
                {
                    if w > 0.0 {
                        assert!(x >= end && w >= 40.0, "{wanted:?} {width}: {c:?}");
                        end = x + w;
                    }
                }
                assert!(end <= width);
                assert!(c.title_w >= 140.0, "{wanted:?} {width}: {c:?}");
            }
        }
    }
}
