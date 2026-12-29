//! Going from place to place, and back to exactly where one was.

use std::collections::HashMap;
use std::rc::Rc;

use melofy_api::{AlbumId, Online, Owner, PlaylistId};

use crate::app::App;
use crate::collection::Page;

/// Enough for an evening; the oldest step is forgotten first.
const MOST: usize = 60;

/// A place and what was seen of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Visit {
    pub page: Page,
    /// What the list was narrowed to.
    pub filter: String,
    pub scroll: f32,
    pub cursor: Option<usize>,
    pub opened: Option<AlbumId>,
}

#[derive(Default)]
pub struct Visits {
    /// Where one came from, the last place at the end.
    way: Vec<Visit>,
    /// How each whole list was left. Its name in the header leads back there.
    kept: HashMap<Page, Visit>,
    /// What the list that is being loaded shall look like.
    pub next: Option<Visit>,
}

impl Visits {
    fn leave(&mut self, here: Visit, remember: bool) {
        if here.filter.is_empty() {
            self.kept.insert(here.page, here.clone());
        }
        if remember {
            if self.way.len() == MOST {
                self.way.remove(0);
            }
            self.way.push(here);
        }
    }
}

impl App {
    fn here(&self) -> Visit {
        let state = self.collection.borrow();
        Visit {
            page: state.page,
            filter: state.filter.clone(),
            scroll: state.scroll,
            cursor: state.cursor,
            opened: state.opened.as_ref().map(|opened| opened.album),
        }
    }

    /// Goes to a place, as it was when it was left.
    pub fn go(self: &Rc<Self>, page: Page) {
        let kept = self.collection.borrow().visits.kept.get(&page).cloned();
        self.move_to(kept.unwrap_or(Visit { page, ..Visit::default() }), true);
    }

    /// Goes to a list with only what has this name.
    pub fn go_filtered(self: &Rc<Self>, page: Page, filter: &str) {
        self.move_to(Visit { page, filter: filter.into(), ..Visit::default() }, true);
    }

    pub fn show_everything(self: &Rc<Self>) {
        let page = self.collection.borrow().page;
        self.go(page);
    }

    /// One step back. False if there is none.
    pub fn step_back(self: &Rc<Self>) -> bool {
        if self.ui().get_full() {
            self.set_full(false);
            return true;
        }
        if self.close_drawer() {
            return true;
        }
        if self.ui().get_searching() {
            self.close_search();
            return true;
        }
        let last = self.collection.borrow_mut().visits.way.pop();
        let Some(visit) = last else { return self.leave_page() };
        self.move_to(visit, false);
        true
    }

    /// Leaves a place that lies inside another one. The four lists stay: Esc must not surprise.
    pub fn leave_page(self: &Rc<Self>) -> bool {
        let here = self.here();
        let inner = matches!(here.page, Page::Artist(_) | Page::Playlist(_) | Page::Settings);
        if inner && !self.collection.borrow().visits.way.is_empty() {
            return self.step_back();
        }
        match here.page {
            Page::Artist(_) => self.go(Page::Artists),
            Page::Playlist(list) => self.go(self.outside(list)),
            Page::Settings => self.go(Page::Albums),
            _ if !here.filter.is_empty() => self.show_everything(),
            _ => return false,
        }
        true
    }

    /// The place from which a list is reached when nobody knows the way.
    fn outside(&self, list: PlaylistId) -> Page {
        let service = |online: &dyn Online| list.is_online() && online.owner(list) == Owner::Service;
        if self.library.online().is_some_and(service) { Page::Online } else { Page::Playlists }
    }

    fn move_to(self: &Rc<Self>, visit: Visit, remember: bool) {
        let here = self.here();
        self.leave_search();
        self.close_drawer();
        if here.page == visit.page && here.filter == visit.filter {
            return;
        }
        let (from, to) = (here.page, visit.page);
        {
            let mut state = self.collection.borrow_mut();
            state.visits.leave(here, remember);
            state.page = visit.page;
            if matches!(visit.page, Page::Albums | Page::Songs | Page::Artists | Page::Playlists) {
                state.library = visit.page;
            }
            state.filter = visit.filter.clone();
            state.visits.next = Some(visit);
        }
        self.clear_selection();
        self.drop_panels();
        self.load_list(true);
        self.turn_page();
        // What had the focus may have gone with the page. A hidden part swallows every key.
        let inner = |page| matches!(page, Page::Artist(_) | Page::Playlist(_) | Page::Settings);
        if to == Page::Settings || (inner(from) && !self.ui().get_list_focused()) {
            self.leave_list();
        }
    }

    /// Keys go to the window, not to a row.
    pub fn leave_list(&self) {
        self.ui().set_list_focused(false);
        self.window.invoke_focus_window();
    }

    /// "Back to Albums"
    pub fn back_text(&self) -> String {
        let page = match self.collection.borrow().visits.way.last() {
            Some(visit) => visit.page,
            None => match self.collection.borrow().page {
                Page::Artist(_) => Page::Artists,
                Page::Playlist(list) => self.outside(list),
                _ => Page::Albums,
            },
        };
        let name = match page {
            Page::Albums => "Albums".into(),
            Page::Songs => "Songs".into(),
            Page::Artists => "Artists".into(),
            Page::Playlists => "Playlists".into(),
            Page::Settings => "Settings".into(),
            Page::Online => "Home".into(),
            Page::Artist(id) => self.library.artist(id).map_or("Artists".into(), |artist| artist.name),
            Page::Playlist(id) => self.library.playlist(id).map_or("Playlists".into(), |list| list.title),
        };
        format!("Back to {}", crate::text::shortened(&name, 32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_way_back_is_remembered_and_limited() {
        let mut visits = Visits::default();
        for step in 0..100 {
            visits.leave(Visit { page: Page::Songs, scroll: step as f32, ..Visit::default() }, true);
        }
        assert_eq!(visits.way.len(), MOST);
        assert_eq!(visits.way.last().map(|visit| visit.scroll), Some(99.0));
        assert_eq!(visits.kept[&Page::Songs].scroll, 99.0);
        // Going back is not a step of its own, and a narrowed list does not replace the whole one.
        visits.leave(Visit { page: Page::Songs, filter: "low".into(), ..Visit::default() }, false);
        assert_eq!((visits.way.len(), visits.kept[&Page::Songs].scroll), (MOST, 99.0));
    }
}
