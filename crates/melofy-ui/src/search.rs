//! One search for everything: music, places, settings and commands.

use std::cell::Cell;
use std::rc::Rc;

use std::time::Duration;

use melofy_api::{AlbumId, AlbumView, Appearance, ArtistId, Command, ListState, PlaylistId, SongId, Sort};
use slint::{Color, SharedString, TimerMode, VecModel};

use crate::app::App;
use crate::collection::{Page, colour, list_note};
use crate::menus::Action;
use crate::worker::{Found, Ids, Job};
use crate::{FindLine, Ui, text};

/// The best few of each kind; the last line of a group shows all.
const EACH: usize = 5;
/// Typing rests when no letter comes for this long.
const TYPING: Duration = Duration::from_millis(350);
const HEADING: f32 = 36.0;
const LINE: f32 = 40.0;

/// What a line does.
#[derive(Clone, Debug)]
pub enum Pick {
    Nothing,
    Act(Action),
    Album(AlbumId),
    Artist(ArtistId),
    Song(SongId),
    Playlist(PlaylistId),
    All(Page),
    /// Every song of the online service with this name.
    OnlineSongs,
}

#[derive(Default)]
pub struct SearchState {
    serial: u64,
    picks: Vec<Pick>,
    cursor: usize,
    query: String,
    local: Found,
    /// The results of the online service, once they were asked for.
    online: Option<PlaylistId>,
    /// Number of lines up to the end of the online results.
    online_end: usize,
}

/// A command as people may call it.
struct Known {
    name: &'static str,
    keys: &'static str,
    also: &'static str,
    action: Action,
}

/// True if every word that was typed begins a word of the text.
pub fn fits(typed: &str, text: &str) -> bool {
    let text = text.to_lowercase();
    let words: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    typed.to_lowercase().split_whitespace().all(|part| words.iter().any(|word| word.starts_with(part)))
}

impl App {
    pub fn wire_search(self: &Rc<Self>, ui: &Ui) {
        let open = self.on(|app, ()| app.open_search(None));
        ui.on_open_search(move || open(()));
        let close = self.on(|app, ()| app.close_search());
        ui.on_close_search(move || close(()));
        ui.on_query_edited(self.on(|app, query: SharedString| app.look_up(&query)));
        ui.on_found_move(self.on(|app, step| app.found_move(step)));
        ui.on_found_hover(self.on(|app, line| app.found_hover(line)));
        let pick = self.on(|app, (line, play): (i32, bool)| app.found_pick(line, play));
        ui.on_found_pick(move |line, play| pick((line, play)));
    }

    fn commands(&self) -> Vec<Known> {
        let known = |name, keys, also, action| Known { name, keys, also, action };
        let covers = self.settings.borrow().album_view == AlbumView::Covers;
        let online = self.library.online().is_some();
        let mut all = vec![
            known("Albums", "Ctrl+1", "go place", Action::Go(Page::Albums)),
            known("Songs", "Ctrl+2", "go place tracks", Action::Go(Page::Songs)),
            known("Artists", "Ctrl+3", "go place", Action::Go(Page::Artists)),
            known("Playlists", "Ctrl+4", "go place", Action::Go(Page::Playlists)),
            known("YouTube Music", "Ctrl+5", "go place online streaming home", Action::Go(Page::Online)),
            known("Settings", "Ctrl+,", "go place options preferences", Action::Go(Page::Settings)),
            known("Play or pause", "Space", "stop start", Action::Send(Command::TogglePlay)),
            known("Next song", "Ctrl+→", "skip", Action::Send(Command::Next)),
            known("Previous song", "Ctrl+←", "back", Action::Send(Command::Previous)),
            known("Shuffle", "", "random order", Action::Shuffle),
            known("Queue", "Ctrl+J", "next upcoming", Action::Queue),
            known("Full Stage", "F11", "lyrics cover screen", Action::Full),
            known("Compact window", "Ctrl+Shift+M", "mini small", Action::Compact),
        ];
        all.retain(|command| online || !matches!(command.action, Action::Go(Page::Online)));
        all.push(if covers {
            known("Show albums as spines", "", "view list", Action::View)
        } else {
            known("Show albums as covers", "", "view grid pictures", Action::View)
        });
        all.push(known("Dark colours", "", "appearance theme mode night", Action::Look(Appearance::Dark)));
        all.push(known("Light colours", "", "appearance theme mode day", Action::Look(Appearance::Light)));
        all.push(known("Colours as in Windows", "", "appearance theme system", Action::Look(Appearance::System)));
        all.push(known("Less movement", "", "motion animation reduced", Action::Reduced));
        if self.status().is_some() {
            all.push(known("Add a music folder", "", "library choose import", Action::ChooseFolder));
            all.push(known("Look for new songs", "", "library rescan update refresh", Action::Rescan));
            all.push(known("Music folders", "", "library settings forget", Action::Setting("Music folders")));
        }
        all.push(known("Volume at the start", "", "settings sound loud", Action::Setting("Sound")));
        all.push(known("About Melofy", "", "version licence help", Action::Setting("About")));
        all
    }

    /// Opens the search. A first letter comes from typing in the Collection.
    pub fn open_search(self: &Rc<Self>, first: Option<&str>) {
        let ui = self.ui();
        ui.set_list_focused(false);
        if let Some(first) = first {
            ui.set_query(first.into());
        }
        ui.set_searching(true);
        self.look_up(&ui.get_query());
        self.window.invoke_focus_search(first.map_or(-1, |text| text.len() as i32));
    }

    pub fn close_search(self: &Rc<Self>) {
        self.leave_search();
        if self.collection.borrow().page == Page::Settings {
            self.window.invoke_focus_window();
        } else {
            self.window.invoke_focus_list();
        }
    }

    pub fn leave_search(&self) {
        self.search.borrow_mut().serial += 1;
        self.ui().set_searching(false);
        self.ui().set_query(SharedString::new());
    }

    /// Commands are there at once, music a moment later: the worker looks at every title.
    pub fn look_up(self: &Rc<Self>, query: &str) {
        let query = query.trim().to_string();
        let mut search = self.search.borrow_mut();
        search.serial += 1;
        search.online = None;
        let serial = search.serial;
        drop(search);
        self.timers.online.stop();
        if !query.is_empty() && self.library.online().is_some() {
            // Not with each letter: the service is asked when typing rests.
            let (ask, text) = (self.on(|app, text: String| app.look_up_online(&text)), query.clone());
            self.timers.online.start(TimerMode::SingleShot, TYPING, move || ask(text.clone()));
        }
        if query.is_empty() {
            self.found(serial, "", &Found::default());
        } else {
            self.work(Job::Find { serial, query });
        }
    }

    fn look_up_online(self: &Rc<Self>, query: &str) {
        let Some(online) = self.library.online() else { return };
        let list = online.find(query);
        self.library.playlist_songs(list);
        self.search.borrow_mut().online = Some(list);
        self.show_found(true);
    }

    /// More has come from the online service.
    pub fn online_changed(self: &Rc<Self>) {
        if self.ui().get_searching() && self.search.borrow().online.is_some() {
            self.show_found(true);
        }
    }

    pub fn found(self: &Rc<Self>, serial: u64, query: &str, music: &Found) {
        let mut search = self.search.borrow_mut();
        if search.serial != serial {
            return;
        }
        search.query = query.into();
        search.local = music.clone();
        drop(search);
        self.show_found(false);
    }

    /// `stay`: the same search with more results, so the chosen line stays chosen.
    fn show_found(self: &Rc<Self>, stay: bool) {
        let (query, music, online, before) = {
            let search = self.search.borrow();
            (search.query.clone(), search.local.clone(), search.online, (search.cursor, search.online_end))
        };
        let query = query.as_str();
        let (mut lines, mut picks, mut y) = (Vec::new(), Vec::new(), 0.0);
        let number = Cell::new(0);
        let mut push = |line: FindLine, pick: Pick| {
            let height = if line.kind == 0 { HEADING } else { LINE };
            lines.push(FindLine { y, ..line });
            picks.push(pick);
            number.set(number.get() + 1);
            y += height;
        };
        let heading = |title: &str| FindLine { title: title.into(), ..FindLine::default() };
        let all = |count: usize, many: &str| FindLine {
            kind: 6,
            title: format!("Show all {}", text::count(count, many, many)).into(),
            ..FindLine::default()
        };

        let ids = &music.albums;
        if !ids.is_empty() {
            push(heading("Albums"), Pick::Nothing);
            for album in ids.iter().take(EACH).filter_map(|id| self.library.album(*id)) {
                let line = FindLine {
                    kind: 2,
                    title: album.title.as_ref().into(),
                    note: album.artist.as_ref().into(),
                    more: text::number(album.year),
                    fill: colour(album.spine),
                    playable: true,
                    ..FindLine::default()
                };
                push(line, Pick::Album(album.id));
            }
            if ids.len() > EACH {
                push(all(ids.len(), "albums"), Pick::All(Page::Albums));
            }
        }
        let ids = &music.songs;
        if !ids.is_empty() {
            push(heading("Songs"), Pick::Nothing);
            for song in ids.iter().take(EACH).filter_map(|id| self.library.song(*id)) {
                let line = FindLine {
                    kind: 4,
                    title: song.title.as_ref().into(),
                    note: slint::format!("{}, {}", song.artist, song.album_title),
                    more: text::clock(song.length).into(),
                    ..FindLine::default()
                };
                push(line, Pick::Song(song.id));
            }
            if ids.len() > EACH {
                push(all(ids.len(), "songs"), Pick::All(Page::Songs));
            }
        }
        let ids = &music.artists;
        if !ids.is_empty() {
            push(heading("Artists"), Pick::Nothing);
            for artist in ids.iter().take(EACH).filter_map(|id| self.library.artist(*id)) {
                let line = FindLine {
                    kind: 3,
                    title: artist.name.as_ref().into(),
                    more: text::count(artist.albums as usize, "album", "albums").into(),
                    playable: true,
                    ..FindLine::default()
                };
                push(line, Pick::Artist(artist.id));
            }
            if ids.len() > EACH {
                push(all(ids.len(), "artists"), Pick::All(Page::Artists));
            }
        }
        let ids = &music.playlists;
        if !ids.is_empty() {
            push(heading("Playlists"), Pick::Nothing);
            for list in ids.iter().take(EACH).filter_map(|id| self.library.playlist(*id)) {
                let line = FindLine {
                    kind: 5,
                    title: list.title.as_ref().into(),
                    more: text::count(list.songs as usize, "song", "songs").into(),
                    fill: list.bands.first().map_or(Color::default(), |band| colour(*band)),
                    playable: true,
                    ..FindLine::default()
                };
                push(line, Pick::Playlist(list.id));
            }
        }
        if let (Some(list), Some(online)) = (online, self.library.online()) {
            let (songs, lists) = (self.library.playlist_songs(list), online.lists(list));
            let nothing = songs.is_empty() && lists.is_empty();
            push(
                heading(&match online.state(list) {
                    ListState::Loading if nothing => format!("{}, searching", online.name()),
                    ListState::Failed(problem) if nothing => text::list_problem(problem, online.name()),
                    ListState::Ready if nothing => format!("{} found nothing", online.name()),
                    _ => online.name().into(),
                }),
                Pick::Nothing,
            );
            for song in songs.iter().take(EACH).filter_map(|id| self.library.song(*id)) {
                let line = FindLine {
                    kind: 4,
                    title: song.title.as_ref().into(),
                    note: song.artist.as_ref().into(),
                    more: if song.length.is_zero() { "".into() } else { text::clock(song.length).into() },
                    ..FindLine::default()
                };
                push(line, Pick::Song(song.id));
            }
            if !songs.is_empty() {
                push(FindLine { kind: 6, title: "Show more songs".into(), ..FindLine::default() }, Pick::OnlineSongs);
            }
            for list in lists.iter().take(2 * EACH).filter_map(|id| self.library.playlist(*id)) {
                let line = FindLine {
                    kind: 5,
                    title: list.title.as_ref().into(),
                    more: list_note(&list).into(),
                    fill: list.bands.first().map_or(Color::default(), |band| colour(*band)),
                    playable: true,
                    ..FindLine::default()
                };
                push(line, Pick::Playlist(list.id));
            }
        }
        let online_end = number.get();
        let commands: Vec<Known> =
            self.commands().into_iter().filter(|c| fits(query, &format!("{} {}", c.name, c.also))).collect();
        if !commands.is_empty() {
            push(heading("Places and commands"), Pick::Nothing);
            for command in commands {
                let line =
                    FindLine { kind: 1, title: command.name.into(), more: command.keys.into(), ..FindLine::default() };
                push(line, Pick::Act(command.action));
            }
        }

        let first = picks.iter().position(|pick| !matches!(pick, Pick::Nothing));
        let (at, old_end) = before;
        // What lies behind the online results moves with them.
        let same = if at >= old_end { Some(at + online_end - old_end) } else { Some(at) };
        let same = same.filter(|at| stay && picks.get(*at).is_some_and(|pick| !matches!(pick, Pick::Nothing)));
        let cursor = same.or(first);
        let ui = self.ui();
        ui.set_found_nothing(if picks.is_empty() {
            slint::format!("Nothing is called {}. Try fewer letters.", query)
        } else {
            SharedString::new()
        });
        ui.set_found_height(y + 24.0);
        ui.set_found(slint::ModelRc::new(VecModel::from(lines)));
        let mut search = self.search.borrow_mut();
        search.picks = picks;
        search.online_end = online_end;
        search.cursor = cursor.unwrap_or(0);
        ui.set_found_cursor(cursor.map_or(-1, |at| at as i32));
    }

    pub fn found_move(&self, step: i32) {
        let mut search = self.search.borrow_mut();
        let mut at = search.cursor as i32 + step;
        // Headings are passed over.
        while search.picks.get(at.max(0) as usize).is_some_and(|pick| matches!(pick, Pick::Nothing)) && at >= 0 {
            at += step;
        }
        if at >= 0 && (at as usize) < search.picks.len() {
            search.cursor = at as usize;
            self.ui().set_found_cursor(at);
        }
    }

    pub fn found_hover(&self, line: i32) {
        self.search.borrow_mut().cursor = line.max(0) as usize;
        self.ui().set_found_cursor(line);
    }

    /// Opens what a line stands for, or plays it. A song has nothing to open.
    pub fn found_pick(self: &Rc<Self>, line: i32, play: bool) {
        let Some(pick) = usize::try_from(line).ok().and_then(|at| self.search.borrow().picks.get(at).cloned()) else {
            return;
        };
        let query = self.ui().get_query().trim().to_string();
        if !matches!(pick, Pick::Nothing) {
            self.close_search();
        }
        match pick {
            Pick::Nothing => {}
            Pick::Act(action) => self.act(action),
            Pick::Album(album) if play => self.send(Command::PlayAlbum { album, from: None }),
            Pick::Album(album) => self.show_album(album),
            Pick::Artist(artist) => {
                if let Some(album) = self.library.artist_albums(artist).first().filter(|_| play) {
                    self.send(Command::PlayAlbum { album: *album, from: None });
                } else {
                    self.go(Page::Artist(artist));
                }
            }
            Pick::Song(song) if song.is_online() => self.send(Command::PlayRadio(song)),
            Pick::OnlineSongs => {
                if let Some(online) = self.library.online() {
                    self.go(Page::Playlist(online.find_songs(&query)));
                }
            }
            Pick::Song(song) => {
                if let Some(song) = self.library.song(song) {
                    self.send(Command::PlayAlbum { album: song.album, from: Some(song.id) });
                }
            }
            Pick::Playlist(playlist) if play => self.send(Command::PlayPlaylist { playlist, from: None }),
            Pick::Playlist(playlist) => self.go(Page::Playlist(playlist)),
            Pick::All(page) => self.go_filtered(page, &query),
        }
    }

    /// Goes to the albums and opens this one between its neighbours.
    pub fn show_album(self: &Rc<Self>, album: AlbumId) {
        self.go(Page::Albums);
        let index = match &self.collection.borrow().ids {
            Ids::Albums(ids) => ids.iter().position(|id| *id == album),
            _ => None,
        };
        if let Some(index) = index {
            self.set_cursor(Some(index), None, true);
            if self.collection.borrow().opened.as_ref().is_none_or(|opened| opened.album != album) {
                self.open_album(index);
            }
        }
    }
}

/// All orders in the sequence of the menu.
pub const SORTS: [Sort; 4] = [Sort::RecentlyAdded, Sort::Title, Sort::Artist, Sort::Year];

#[cfg(test)]
mod tests {
    use super::fits;

    #[test]
    fn beginnings_of_words_are_enough() {
        assert!(fits("al cov", "Show albums as covers"));
        assert!(fits("", "anything"));
        assert!(!fits("bums", "Show albums as covers"));
    }
}
