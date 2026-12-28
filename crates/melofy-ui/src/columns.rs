//! The columns of the song table: which ones there is room for, and where they stand.

use melofy_api::SongColumns;

use crate::Columns;
use crate::app::App;

const GAP: f32 = 18.0;
const END: f32 = 12.0;
const TIME: f32 = 58.0;
const YEAR: f32 = 44.0;
/// Below this width of the list, the album and the year give their room to title and artist.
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
    // The mark of the song that plays needs its place even without numbers.
    let title_x = 44.0;
    let parts = [5.0, if wanted.artist { 3.0 } else { 0.0 }, if album { 4.0 } else { 0.0 }];
    let gaps = parts[1..].iter().filter(|part| **part > 0.0).count() as f32 * GAP;
    let unit = (right - title_x - gaps).max(0.0) / parts.iter().sum::<f32>();
    let wide = parts.map(|part| (part * unit).floor());
    let artist_x = title_x + wide[0] + GAP;
    let album_x = if wide[1] > 0.0 { artist_x + wide[1] + GAP } else { artist_x };
    Columns {
        number: wanted.number,
        title_x,
        title_w: wide[0],
        artist_x,
        artist_w: wide[1],
        album_x,
        album_w: wide[2],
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_never_overlap() {
        for bits in 0..32 {
            let on = |bit: u32| bits >> bit & 1 == 1;
            let wanted = SongColumns { number: on(0), artist: on(1), album: on(2), year: on(3), time: on(4) };
            for width in [380.0, 432.0, 591.0, 592.0, 755.0, 1400.0] {
                let c = columns(wanted, width);
                let mut end = 0.0;
                for (x, w) in [
                    (c.title_x, c.title_w),
                    (c.artist_x, c.artist_w),
                    (c.album_x, c.album_w),
                    (c.year_x, c.year_w),
                    (c.time_x, c.time_w),
                ] {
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
