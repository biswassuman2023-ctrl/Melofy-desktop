//! A small model whose rows are used again and again while the list scrolls.

use std::ops::Range;
use std::rc::Rc;

use slint::{Model, ModelRc, VecModel};

pub trait RowData: Clone + PartialEq + 'static {
    /// A row that is not in use lies outside the view.
    fn unused() -> Self;
    fn index(&self) -> i32;
}

pub struct Rows<T: RowData> {
    model: Rc<VecModel<T>>,
}

impl<T: RowData> Rows<T> {
    pub fn new() -> Self {
        Self { model: Rc::new(VecModel::default()) }
    }

    pub fn model(&self) -> ModelRc<T> {
        self.model.clone().into()
    }

    pub fn clear(&self) {
        if self.model.row_count() > 0 {
            self.model.set_vec(Vec::new());
        }
    }

    /// Shows `range`. Index i always lives in slot i modulo the number of slots, so scrolling by
    /// one row changes one slot. With `fresh`, rows that stay visible are built again too.
    pub fn show(&self, range: Range<usize>, fresh: bool, mut build: impl FnMut(usize) -> Option<T>) {
        let slots = self.model.row_count();
        if range.len() > slots {
            // Eight more than needed, because a scrolled view shows one row more or less.
            self.model.set_vec(vec![T::unused(); range.len() + 8]);
        }
        let slots = self.model.row_count();
        if slots == 0 {
            return;
        }
        let mut used = vec![false; slots];
        for index in range {
            let slot = index % slots;
            used[slot] = true;
            let old = self.model.row_data(slot);
            if !fresh && old.as_ref().is_some_and(|row| row.index() == index as i32) {
                continue;
            }
            let row = build(index).unwrap_or_else(T::unused);
            if old.as_ref() != Some(&row) {
                self.model.set_row_data(slot, row);
            }
        }
        for (slot, _) in used.iter().enumerate().filter(|(_, used)| !**used) {
            if self.model.row_data(slot).is_some_and(|row| row.index() >= 0) {
                self.model.set_row_data(slot, T::unused());
            }
        }
    }
}
