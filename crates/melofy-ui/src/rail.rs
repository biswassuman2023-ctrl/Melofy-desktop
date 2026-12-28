//! The rail at the right margin: letters or years, and quick movement through long lists.

use std::rc::Rc;

use melofy_api::Sort;
use slint::VecModel;

use crate::app::App;
use crate::collection::{CollectionState, Page};
use crate::worker::Ids;

impl App {
    pub fn rail_to(self: &Rc<Self>, at: f32) {
        let (scroll, label) = {
            let state = self.collection.borrow();
            let scroll = state.geometry.max_scroll(state.view.1) * at.clamp(0.0, 1.0);
            let first = state.geometry.visible(scroll, state.view.1).start + 1;
            (scroll, self.rail_key(&state, first))
        };
        self.ui().set_rail_label(label.into());
        self.scroll_to(scroll, false);
    }

    /// What a row is filed under: a letter, or a year. Empty if the order has no such sign.
    fn rail_key(&self, state: &CollectionState, index: usize) -> String {
        let letter = |name: &str| {
            let first = name.chars().find(|c| c.is_alphanumeric());
            first.map_or("–".into(), |c| if c.is_ascii_digit() { "#".into() } else { c.to_uppercase().to_string() })
        };
        match &state.ids {
            Ids::Albums(ids) => ids.get(index).and_then(|id| self.library.album(*id)).map(|album| match state.sort() {
                _ if matches!(state.page, Page::Artist(_)) => String::new(),
                Sort::Title => letter(&album.title),
                Sort::Artist => letter(&album.artist),
                Sort::Year => album.year.to_string(),
                Sort::RecentlyAdded => String::new(),
            }),
            Ids::Songs(ids) if state.page == Page::Songs => {
                ids.get(index).and_then(|id| self.library.song(*id)).map(|song| match state.sort() {
                    Sort::Title => letter(&song.title),
                    Sort::Artist => letter(&song.artist),
                    Sort::Year => self.library.album(song.album).map_or(String::new(), |album| album.year.to_string()),
                    Sort::RecentlyAdded => String::new(),
                })
            }
            Ids::Artists(ids) => ids.get(index).and_then(|id| self.library.artist(*id)).map(|a| letter(&a.name)),
            _ => None,
        }
        .unwrap_or_default()
    }

    pub fn show_rail(&self) {
        let state = self.collection.borrow();
        let count = state.ids.len();
        let mut marks: Vec<(String, usize)> = Vec::new();
        let mut index = 0;
        // Each step finds the next group by halving, so 50,000 songs need a few hundred looks.
        // Other scripts follow the Latin letters and could be many: 80 groups are the limit.
        while index < count && marks.len() < 80 {
            let key = self.rail_key(&state, index);
            if key.is_empty() {
                break;
            }
            let (mut low, mut high) = (index + 1, count);
            while low < high {
                let middle = low + (high - low) / 2;
                if self.rail_key(&state, middle) == key { low = middle + 1 } else { high = middle }
            }
            marks.push((key, index));
            index = low;
        }
        let run = (state.view.1 - 28.0).max(1.0);
        let last = state.geometry.max_scroll(state.view.1).max(1.0);
        let mut shown: Vec<crate::RailMark> = Vec::new();
        let mut free = -1.0_f32;
        for (key, index) in marks {
            let at = (state.geometry.y(index) / last).min(1.0);
            // Labels of 11 px need 15 px each; what does not fit is left out.
            if at * run >= free {
                free = at * run + 15.0;
                shown.push(crate::RailMark { text: key.into(), at });
            }
        }
        self.ui().set_rail(slint::ModelRc::new(VecModel::from(shown)));
    }
}
