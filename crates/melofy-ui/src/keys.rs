//! The keyboard, as listed in the interaction table of the creative direction.

use std::rc::Rc;

use melofy_api::Command;
use slint::SharedString;
use slint::platform::Key;

use crate::app::App;
use crate::collection::Page;
use crate::{Ui, text};

fn is(text: &str, key: Key) -> bool {
    text == SharedString::from(key).as_str()
}

impl App {
    pub fn wire_keys(self: &Rc<Self>, ui: &Ui) {
        let key = self.on(|app, (text, control, shift, alt): (SharedString, bool, bool, bool)| {
            app.key(&text, control, shift, alt)
        });
        ui.on_key(move |text, control, shift, alt| key((text, control, shift, alt)));
        let list = self.on(|app, (text, shift, repeat): (SharedString, bool, bool)| app.list_key(&text, shift, repeat));
        ui.on_list_key(move |text, shift, repeat| list((text, shift, repeat)));
        let open = self.on(|app, ()| app.open_search(None));
        ui.on_open_search(move || open(()));
        let close = self.on(|app, ()| app.close_search());
        ui.on_close_search(move || close(()));
        ui.on_clock(|seconds| text::clock(std::time::Duration::from_secs_f32(seconds.max(0.0))).into());
    }

    /// Keys that no focused element wanted.
    fn key(self: &Rc<Self>, text: &str, control: bool, shift: bool, alt: bool) -> bool {
        let compact = self.compact.borrow().is_some();
        if is(text, Key::F11) {
            if !compact {
                self.set_full(!self.ui().get_full());
            }
        } else if control && !alt {
            return self.control_key(text, shift, compact);
        } else if is(text, Key::Escape) {
            return self.escape(compact);
        } else if text == " " {
            self.send(Command::TogglePlay);
        } else if compact || alt {
            return false;
        } else if is(text, Key::Tab) || is(text, Key::Backtab) {
            return false;
        } else if is(text, Key::DownArrow) || is(text, Key::UpArrow) || is(text, Key::PageDown) || is(text, Key::PageUp) {
            // Nothing has the focus: the arrows mean the list.
            self.ui().set_keyboard(true);
            self.window.invoke_focus_list();
        } else if is(text, Key::LeftArrow) || is(text, Key::RightArrow) {
            if !self.ui().get_full() {
                return false;
            }
            self.send(Command::SeekBy(if is(text, Key::RightArrow) { 5 } else { -5 }));
        } else if text.chars().next().is_some_and(writes) && !self.ui().get_full() {
            self.open_search(Some(text));
        } else {
            return false;
        }
        true
    }

    fn control_key(self: &Rc<Self>, text: &str, shift: bool, compact: bool) -> bool {
        if is(text, Key::LeftArrow) {
            self.send(Command::Previous);
            return true;
        }
        if is(text, Key::RightArrow) {
            self.send(Command::Next);
            return true;
        }
        // Some layouts deliver control characters instead of letters: Ctrl+K as 0x0B.
        let letter = match text.chars().next() {
            Some(c @ '\u{1}'..='\u{1a}') => (c as u8 + b'a' - 1) as char,
            Some(c) => c.to_ascii_lowercase(),
            None => return false,
        };
        match letter {
            'm' if shift => self.set_compact(!compact),
            _ if compact => return false,
            '1' => self.go_and_leave_full(Page::Albums),
            '2' => self.go_and_leave_full(Page::Songs),
            '3' => self.go_and_leave_full(Page::Artists),
            '4' => self.go_and_leave_full(Page::Playlists),
            'k' | 'f' => {
                self.set_full(false);
                self.open_search(None);
            }
            'j' => self.toggle_queue(),
            _ => return false,
        }
        true
    }

    fn go_and_leave_full(self: &Rc<Self>, page: Page) {
        self.set_full(false);
        self.go(page);
    }

    /// Goes back one step: the topmost thing closes first.
    fn escape(self: &Rc<Self>, compact: bool) -> bool {
        let ui = self.ui();
        if compact {
            self.set_compact(false);
        } else if ui.get_queue_open() {
            self.toggle_queue();
        } else if ui.get_full() {
            self.set_full(false);
        } else if ui.get_searching() {
            self.close_search();
        } else {
            return self.go_back();
        }
        true
    }

    /// Opens the search for the visible list. A first letter comes from typing in the Collection.
    pub fn open_search(self: &Rc<Self>, first: Option<&str>) {
        // An artist's page is short; there the search means the place it belongs to.
        let page = self.collection.borrow().page;
        if matches!(page, Page::Artist(_) | Page::Playlist(_)) {
            self.go_back();
        }
        let ui = self.ui();
        ui.set_list_focused(false);
        self.collection.borrow_mut().searching = true;
        ui.set_searching(true);
        if let Some(first) = first {
            ui.set_query(first.into());
            self.collection.borrow_mut().filter = first.trim().to_string();
            self.load_list(false);
        }
        self.window.invoke_focus_search(first.map_or(-1, |text| text.len() as i32));
    }

    pub fn close_search(self: &Rc<Self>) {
        let ui = self.ui();
        ui.set_searching(false);
        ui.set_query(SharedString::new());
        let mut state = self.collection.borrow_mut();
        state.searching = false;
        let filtered = !std::mem::take(&mut state.filter).is_empty();
        drop(state);
        if filtered {
            self.load_list(true);
        }
        self.window.invoke_focus_list();
    }

    /// Keys while a row has the focus. An empty text only makes sure that there is a cursor.
    fn list_key(self: &Rc<Self>, text: &str, shift: bool, _repeat: bool) -> bool {
        let state = self.collection.borrow();
        let (count, cursor, track, scroll, g) =
            (state.ids.len(), state.cursor, state.track, state.scroll, state.geometry);
        drop(state);
        if count == 0 {
            return false;
        }
        let Some(index) = cursor else {
            let starts = ["", "\r", "\n"].contains(&text) || [Key::DownArrow, Key::UpArrow, Key::Home].iter().any(|k| is(text, *k));
            if starts {
                // The first row that can be seen completely.
                let first = (((scroll - g.head) / g.pitch()).ceil().max(0.0) as usize).min(count - 1);
                self.set_cursor(Some(first), None, true);
            }
            return starts;
        };
        let tracks = self.tracks_at_cursor();
        let last = count - 1;
        let page = self.page_rows();
        let (to, to_track) = if is(text, Key::DownArrow) {
            match (tracks, track) {
                (Some(songs), None) if songs > 0 => (index, Some(0)),
                (Some(songs), Some(at)) if at + 1 < songs => (index, Some(at + 1)),
                _ => ((index + 1).min(last), None),
            }
        } else if is(text, Key::UpArrow) {
            match track {
                Some(0) => (index, None),
                Some(at) => (index, Some(at - 1)),
                None => (index.saturating_sub(1), None),
            }
        } else if is(text, Key::PageDown) {
            ((index + page).min(last), None)
        } else if is(text, Key::PageUp) {
            (index.saturating_sub(page), None)
        } else if is(text, Key::Home) {
            (0, None)
        } else if is(text, Key::End) {
            (last, None)
        } else if is(text, Key::Return) {
            match track {
                Some(track) => self.track_play(track),
                None => self.enter(index),
            }
            return true;
        } else if is(text, Key::RightArrow) {
            if tracks.is_none() {
                self.open_album(index);
            }
            return true;
        } else if is(text, Key::LeftArrow) {
            self.close_album(false);
            return true;
        } else if is(text, Key::Menu) || (shift && is(text, Key::F10)) {
            self.menu_at_cursor();
            return true;
        } else {
            return false;
        };
        self.set_cursor(Some(to), to_track, true);
        self.move_selection(to);
        true
    }

    /// Enter plays; on names and playlists it goes there first, where one more Enter plays.
    fn enter(self: &Rc<Self>, index: usize) {
        let page = self.collection.borrow().page;
        match page {
            Page::Artists | Page::Playlists => self.row_click(index),
            _ => self.row_play(index),
        }
    }
}

/// Letters, digits and signs; not the private range in which Slint reports special keys.
fn writes(c: char) -> bool {
    !c.is_control() && !c.is_whitespace() && !('\u{E000}'..='\u{F8FF}').contains(&c)
}
