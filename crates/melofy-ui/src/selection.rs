//! Choosing several rows, and what can be done with all of them.

use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;

use melofy_api::{Command, SongId};

use crate::app::{App, Undo};
use crate::text;
use crate::worker::Ids;

/// Kept by identifier, so that a changed order or a new song does not choose something else.
#[derive(Default)]
pub struct Selection {
    chosen: HashSet<u32>,
    /// Where Shift counts from.
    anchor: Option<u32>,
}

impl Selection {
    pub fn has(&self, id: u32) -> bool {
        self.chosen.contains(&id)
    }

    fn one(&mut self, id: u32) {
        self.chosen.clear();
        self.chosen.insert(id);
        self.anchor = Some(id);
    }

    fn turn(&mut self, id: u32) {
        if !self.chosen.remove(&id) {
            self.chosen.insert(id);
        }
        self.anchor = Some(id);
    }

    /// Everything from the anchor to `index` instead of what was chosen.
    fn reach(&mut self, ids: &[u32], index: usize) {
        let from = self.anchor.and_then(|anchor| ids.iter().position(|id| *id == anchor)).unwrap_or(index);
        self.anchor = ids.get(from).copied();
        let (first, last) = (from.min(index), from.max(index).min(ids.len().saturating_sub(1)));
        self.chosen = ids.get(first..=last).unwrap_or_default().iter().copied().collect();
    }
}

/// The numbers of the songs or albums of a list. Other lists cannot be chosen from.
fn numbers(ids: &Ids) -> Option<Vec<u32>> {
    match ids {
        Ids::Albums(ids) => Some(ids.iter().map(|id| id.0).collect()),
        Ids::Songs(ids) => Some(ids.iter().map(|id| id.0).collect()),
        _ => None,
    }
}

impl App {
    /// A click with Ctrl or Shift. False if this list has no selection.
    pub fn choose(&self, index: usize, reach: bool) -> bool {
        let mut state = self.collection.borrow_mut();
        let Some(ids) = numbers(&state.ids) else { return false };
        let Some(id) = ids.get(index).copied() else { return false };
        if reach {
            state.selection.reach(&ids, index);
        } else {
            state.selection.turn(id);
        }
        drop(state);
        self.show_selection();
        true
    }

    /// A song is chosen by a plain click or by the arrow keys; an album is not, it opens.
    pub fn choose_one(&self, index: usize) {
        let mut state = self.collection.borrow_mut();
        match state.song_at(index) {
            Some(song) => state.selection.one(song.0),
            None => state.selection = Selection::default(),
        }
        drop(state);
        self.show_selection();
    }

    /// After the cursor moved by keys.
    pub fn move_selection(&self, from: usize, to: usize, reach: bool) {
        if !reach {
            return self.choose_one(to);
        }
        let mut state = self.collection.borrow_mut();
        let Some(ids) = numbers(&state.ids) else { return };
        if state.selection.chosen.is_empty() {
            state.selection.anchor = ids.get(from).copied();
        }
        state.selection.reach(&ids, to);
        drop(state);
        self.show_selection();
    }

    pub fn select_all(&self) {
        let mut state = self.collection.borrow_mut();
        let Some(ids) = numbers(&state.ids) else { return };
        state.selection.chosen = ids.into_iter().collect();
        drop(state);
        self.show_selection();
    }

    pub fn clear_selection(&self) {
        self.collection.borrow_mut().selection = Selection::default();
        self.show_selection();
    }

    /// Number of chosen rows if they count as several. One song is only where the user is.
    pub fn chosen(&self) -> usize {
        let state = self.collection.borrow();
        match (&state.ids, state.selection.chosen.len()) {
            (Ids::Songs(_), 1) => 0,
            (_, number) => number,
        }
    }

    pub fn show_selection(&self) {
        let number = self.chosen();
        let albums = matches!(self.collection.borrow().ids, Ids::Albums(_));
        let (one, many) = if albums { ("album chosen", "albums chosen") } else { ("song chosen", "songs chosen") };
        self.ui().set_chosen(number as i32);
        self.ui().set_chosen_text(text::count(number, one, many).into());
        self.show_rows(true);
    }

    /// All chosen songs in the order of the list; albums give all of theirs.
    pub fn chosen_songs(&self) -> Arc<[SongId]> {
        let state = self.collection.borrow();
        let chosen = &state.selection;
        match &state.ids {
            Ids::Songs(ids) => ids.iter().copied().filter(|id| chosen.has(id.0)).collect(),
            Ids::Albums(ids) => {
                ids.iter().filter(|id| chosen.has(id.0)).flat_map(|id| self.library.album_songs(*id).to_vec()).collect()
            }
            _ => Arc::new([]),
        }
    }

    /// 0 play, 1 play next, 2 add to queue, 3 clear.
    pub fn selection_act(self: &Rc<Self>, what: i32) {
        let songs = self.chosen_songs();
        match what {
            0 if !songs.is_empty() => self.send(Command::PlaySongs(songs)),
            1 => self.play_next(songs),
            2 => self.add_to_queue(songs),
            _ => {}
        }
        self.clear_selection();
        self.window.invoke_focus_list();
    }

    /// While listening together as a guest, songs go to the queue of the host.
    fn ask_host(&self, songs: &[SongId]) -> bool {
        !songs.is_empty() && self.extras.as_ref().is_some_and(|extras| extras.ask_host(songs))
    }

    pub fn play_next(self: &Rc<Self>, songs: Arc<[SongId]>) {
        if self.ask_host(&songs) {
            return;
        }
        let message = match songs.len() {
            0 => return,
            1 => "1 song plays next.".into(),
            many => format!("{} play next.", text::count(many, "song", "songs")),
        };
        self.send(Command::QueueSongs { songs, next: true });
        self.say(message);
    }

    pub fn add_to_queue(self: &Rc<Self>, songs: Arc<[SongId]>) {
        if self.ask_host(&songs) {
            return;
        }
        if !songs.is_empty() {
            let message = format!("{} added to the queue.", text::count(songs.len(), "song", "songs"));
            self.send(Command::QueueSongs { songs, next: false });
            self.say(message);
        }
    }

    pub fn clear_queue(self: &Rc<Self>) {
        let number = self.queue.borrow().upcoming.len();
        if number > 0 {
            self.send(Command::ClearUpcoming);
            self.say_undo(format!("{} left the queue.", text::count(number, "song", "songs")), Undo::Queue);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shift_counts_from_the_last_plain_choice() {
        let ids = [7, 3, 9, 4, 5];
        let mut selection = Selection::default();
        selection.one(9);
        selection.reach(&ids, 4);
        assert_eq!(selection.chosen, HashSet::from([9, 4, 5]));
        selection.reach(&ids, 0);
        assert_eq!(selection.chosen, HashSet::from([7, 3, 9]));
        selection.turn(3);
        assert!(!selection.has(3) && selection.has(7));
        // The anchor has left the library.
        selection.anchor = Some(100);
        selection.reach(&ids, 1);
        assert_eq!(selection.chosen, HashSet::from([3]));
        selection.reach(&[], 1);
        assert!(selection.chosen.is_empty());
    }
}
