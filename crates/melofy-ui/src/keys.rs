//! The keyboard, as listed in the interaction table of the creative direction.

use std::rc::Rc;

use melofy_api::{Command, Side};
use slint::SharedString;
use slint::platform::Key;

use crate::app::App;
use crate::collection::Page;
use crate::worker::ListKind;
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
        let all = self.on(|app, ()| app.select_all());
        ui.on_select_all(move || all(()));
        ui.on_clock(|seconds| text::clock(std::time::Duration::from_secs_f32(seconds.max(0.0))).into());
    }

    /// Keys that no focused element wanted.
    fn key(self: &Rc<Self>, text: &str, control: bool, shift: bool, alt: bool) -> bool {
        let compact = self.compact.borrow().is_some();
        if is(text, Key::F11) {
            if !compact {
                self.set_full(!self.ui().get_full());
            }
        } else if is(text, Key::F1) {
            self.set_full(false);
            self.open_setting("Keyboard");
        } else if control && !alt {
            return self.control_key(text, shift, compact);
        } else if is(text, Key::Escape) {
            return self.escape(compact);
        } else if alt && !compact && is(text, Key::LeftArrow) {
            return self.step_back();
        } else if text == " " {
            self.send(Command::TogglePlay);
        } else if compact || alt || is(text, Key::Tab) || is(text, Key::Backtab) {
            return false;
        } else if is(text, Key::DownArrow) || is(text, Key::UpArrow) || is(text, Key::PageDown) || is(text, Key::PageUp)
        {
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
            '5' if self.library.online().is_some() => self.go_and_leave_full(Page::Online),
            '+' | '=' => self.zoom(1),
            '-' => self.zoom(-1),
            '0' => self.zoom(0),
            ',' => self.go_and_leave_full(Page::Settings),
            'f' if !self.ui().get_full() && self.collection.borrow().page == Page::Settings => {
                self.window.invoke_focus_setting();
            }
            'k' | 'f' => {
                self.set_full(false);
                self.open_search(None);
            }
            'j' => self.toggle_side(Side::Queue),
            'l' => self.toggle_side(Side::Lyrics),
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
        } else if ui.get_full() {
            self.set_full(false);
        } else if self.close_drawer() {
            self.window.invoke_focus_window();
        } else if !self.side_docked() && self.side() != Side::None {
            // Beside the list it is not in the way.
            self.show_side(Side::None);
        } else if ui.get_searching() {
            self.close_search();
        } else if ui.get_chosen() > 0 {
            self.clear_selection();
        } else {
            return self.leave_page();
        }
        true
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
            let starts = ["", "\r", "\n"].contains(&text)
                || [Key::DownArrow, Key::UpArrow, Key::Home].iter().any(|k| is(text, *k));
            if starts {
                // The first row that can be seen completely.
                let first = (((scroll - g.head) / g.pitch()).ceil().max(0.0) as usize).min(count - 1);
                self.set_cursor(Some(first), None, true);
            }
            return starts;
        };
        let tracks = self.tracks_at_cursor();
        let grid = g.columns > 1;
        let last = count - 1;
        let page = self.page_rows();
        let (to, to_track) = if is(text, Key::DownArrow) {
            match (tracks, track) {
                (Some(songs), None) if songs > 0 => (index, Some(0)),
                (Some(songs), Some(at)) if at + 1 < songs => (index, Some(at + 1)),
                // From a row that is not full, the last tile is the nearest one below.
                _ if g.row_of(index) < g.row_of(last) => ((index + g.columns).min(last), None),
                _ => (index, None),
            }
        } else if is(text, Key::UpArrow) {
            match track {
                Some(0) => (index, None),
                Some(at) => (index, Some(at - 1)),
                None if index >= g.columns => (index - g.columns, None),
                None => (index, None),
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
                None if shift && grid => self.toggle_album(index),
                Some(track) => self.track_play(track),
                None => self.enter(index),
            }
            return true;
        } else if grid && track.is_none() && is(text, Key::RightArrow) {
            ((index + 1).min(last), None)
        } else if grid && track.is_none() && is(text, Key::LeftArrow) {
            (index.saturating_sub(1), None)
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
        if to_track.is_none() {
            self.move_selection(index, to, shift);
        }
        true
    }

    /// Enter plays; on names and playlists it goes there first, where one more Enter plays.
    fn enter(self: &Rc<Self>, index: usize) {
        let kind = self.collection.borrow().ids.kind();
        match kind {
            ListKind::Artists | ListKind::Playlists => self.row_click(index, false, false),
            _ => self.row_play(index),
        }
    }
}

/// Letters, digits and signs; not the private range in which Slint reports special keys.
fn writes(c: char) -> bool {
    !c.is_control() && !c.is_whitespace() && !('\u{E000}'..='\u{F8FF}').contains(&c)
}
