//! One search for everything. YouTube Music comes first, then the music on this computer, then places
//! and commands.

use std::rc::Rc;
use std::time::Duration;

use melofy_api::{
    AlbumId, Appearance, ArtistId, Command, ListState, MenuPlace, Playlist, PlaylistId, Side, Sleep, Song, SongId, Sort,
};
use slint::{Model, SharedString, TimerMode, VecModel};

use crate::app::App;
use crate::art::{Art, Asker, Size};
use crate::collection::{Page, list_note, plate};
use crate::menus::Action;
use crate::worker::{Found, Ids, Job};
use crate::{FindLine, Ui, text};

/// The best few of each kind; the last line of a group shows all.
const EACH: usize = 5;
/// Typing rests when no letter comes for this long.
const TYPING: Duration = Duration::from_millis(250);
/// Songs of the online service, and lists of it.
const ONLINE_SONGS: usize = 6;
const ONLINE_LISTS: usize = 10;
/// Artists or albums that are meant most, above the songs.
const MEANT: usize = 2;
const SUGGESTIONS: usize = 5;
/// Shelves of the front page below an empty field, and how much of each.
const SHELVES: usize = 4;
const ON_SHELF: usize = 5;
const HEADING: f32 = 44.0;
const SUGGESTION: f32 = 40.0;
const LINE: f32 = 52.0;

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
    /// Searches for this instead.
    Suggestion(SharedString),
}

#[derive(Default)]
pub struct SearchState {
    serial: u64,
    picks: Vec<Pick>,
    lines: Rc<VecModel<FindLine>>,
    /// The picture of each line.
    arts: Vec<Option<Art>>,
    cursor: usize,
    query: String,
    local: Found,
    /// The results of the online service, once they were asked for.
    online: Option<Results>,
    /// Those of the search before, shown until the new ones are there.
    before: Option<Results>,
    /// The user has chosen a line.
    moved: bool,
    /// Suggestions for what was typed. The old ones stay until the new ones are there.
    words: Vec<SharedString>,
    /// The user has decided what to search for, so no other words are suggested any more.
    settled: bool,
}

/// Lists of the online service for one text.
#[derive(Clone, Copy)]
struct Results {
    /// What the service makes of the text: words to complete it, and what is mostly meant.
    suggested: PlaylistId,
    /// Songs as their artists have published them.
    songs: PlaylistId,
    /// The best of every kind, asked for when the songs are there: so fast typing asks only once each
    /// time.
    all: Option<PlaylistId>,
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
        ui.set_found(slint::ModelRc::from(self.search.borrow().lines.clone()));
        let close = self.on(|app, ()| app.close_search());
        ui.on_close_search(move || close(()));
        ui.on_query_edited(self.on(|app, query: SharedString| app.look_up(&query)));
        ui.on_found_move(self.on(|app, step| app.found_move(step)));
        ui.on_found_hover(self.on(|app, line| app.found_hover(line)));
        let pick = self.on(|app, (line, play): (i32, bool)| app.found_pick(line, play));
        ui.on_found_pick(move |line, play| pick((line, play)));
        ui.on_found_enter(self.on(|app, play| app.found_enter(play)));
    }

    fn commands(&self) -> Vec<Known> {
        let known = |name, keys, also, action| Known { name, keys, also, action };
        let online = self.library.online().is_some();
        let mut all = vec![
            known("Albums", "Ctrl+1", "go place", Action::Go(Page::Albums)),
            known("Songs", "Ctrl+2", "go place tracks", Action::Go(Page::Songs)),
            known("Artists", "Ctrl+3", "go place", Action::Go(Page::Artists)),
            known("Playlists", "Ctrl+4", "go place", Action::Go(Page::Playlists)),
            known("Home", "Ctrl+5", "go place online streaming youtube music", Action::Go(Page::Online)),
            known("Settings", "Ctrl+,", "go place options preferences", Action::Go(Page::Settings)),
            known("Play or pause", "Space", "stop start", Action::Send(Command::TogglePlay)),
            known("Next song", "Ctrl+→", "skip", Action::Send(Command::Next)),
            known("Previous song", "Ctrl+←", "back", Action::Send(Command::Previous)),
            known("Shuffle", "", "random order", Action::Shuffle),
            known("Up next", "Ctrl+J", "queue upcoming", Action::Side(Side::Queue)),
            known("Lyrics", "Ctrl+L", "words text sing", Action::Side(Side::Lyrics)),
            known("Full player", "F11", "lyrics cover screen", Action::Full),
            known("Mini player", "Ctrl+Shift+M", "compact small window", Action::Compact),
        ];
        all.retain(|command| online || !matches!(command.action, Action::Go(Page::Online)));
        all.push(if self.settings.borrow().menu == MenuPlace::Left {
            known("Let the menu float", "", "main top place floating", Action::Menu(MenuPlace::Floating))
        } else {
            known("Menu at the left", "", "main side rail place", Action::Menu(MenuPlace::Left))
        });
        all.push(known("Dark colours", "", "appearance theme mode night", Action::Look(Appearance::Dark)));
        all.push(known("Light colours", "", "appearance theme mode day", Action::Look(Appearance::Light)));
        all.push(known("Colours as in Windows", "", "appearance theme system", Action::Look(Appearance::System)));
        all.push(known("Less movement", "", "motion animation reduced", Action::Reduced));
        if self.status().is_some() {
            all.push(known("Add a music folder", "", "library choose import", Action::ChooseFolder));
            all.push(known("Look for new songs", "", "library rescan update refresh", Action::Rescan));
            all.push(known("Music folders", "", "library settings forget", Action::Setting("Folders")));
        }
        all.push(known("Volume at the start", "", "settings sound loud", Action::Setting("Sound")));
        let sleep = |minutes: u64| Action::Sleep(Some(Sleep::After(Duration::from_secs(minutes * 60))));
        all.push(known("Stop in 30 minutes", "", "sleep timer end", sleep(30)));
        all.push(known("Stop in 1 hour", "", "sleep timer end", sleep(60)));
        all.push(known("Stop after this song", "", "sleep timer end", Action::Sleep(Some(Sleep::EndOfSong))));
        if self.snapshot.borrow().sleep.is_some() {
            all.push(known("Cancel the sleep timer", "", "stop", Action::Sleep(None)));
        }
        all.push(known("Equaliser", "", "equalizer bass treble sound settings", Action::Setting("Equaliser")));
        all.push(known("Speakers or headphones", "", "output device sound settings", Action::Setting("Sound")));
        all.push(known("Crossfade and speed", "", "gapless playback settings", Action::Setting("Playback")));
        if self.extras.is_some() {
            all.push(known("Listen together", "", "jam room party friends", Action::Setting("Together")));
            let words = "discord last.fm lastfm scrobble spotify transfer import settings";
            all.push(known("Connections", "", words, Action::Setting("Connections")));
        }
        all.push(known("Account", "", "google youtube sign in history settings", Action::Setting("Account")));
        all.push(known("Themes", "", "colours colors look appearance settings", Action::Setting("Appearance")));
        all.push(known("Keyboard shortcuts", "F1", "keys help settings", Action::Setting("Keyboard")));
        all.push(known("Larger", "Ctrl++", "zoom size bigger", Action::Zoom(1)));
        all.push(known("Smaller", "Ctrl+-", "zoom size", Action::Zoom(-1)));
        all.push(known("Quit Melofy", "", "exit close end", Action::Quit));
        if self.updates.is_some() {
            all.push(known("Look for updates", "", "new version upgrade", Action::LookForUpdates));
        }
        all.push(known("About Melofy", "", "version licence help", Action::Setting("About")));
        all
    }

    /// Opens the search. A first letter comes from typing in the list.
    pub fn open_search(self: &Rc<Self>, first: Option<&str>) {
        let ui = self.ui();
        self.close_drawer();
        ui.set_list_focused(false);
        if ui.get_searching() && first.is_none() {
            return self.window.invoke_focus_search(-1);
        }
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
        let mut search = self.search.borrow_mut();
        search.serial += 1;
        (search.online, search.before) = (None, None);
        search.words.clear();
        search.arts.clear();
        search.lines.set_vec(Vec::new());
        drop(search);
        self.ui().set_searching(false);
        self.ui().set_query(SharedString::new());
    }

    /// Commands are there at once, music a moment later: the worker looks at every title.
    pub fn look_up(self: &Rc<Self>, query: &str) {
        let query = query.trim().to_string();
        let mut search = self.search.borrow_mut();
        search.serial += 1;
        (search.moved, search.settled) = (false, false);
        if query.is_empty() {
            search.words.clear();
        }
        search.before = if query.is_empty() { None } else { search.online.take().or(search.before) };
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
        self.timers.online.stop();
        let results = Results { suggested: online.suggestions(query), songs: online.find_songs(query), all: None };
        // Asking for the rows is what starts to load them.
        self.library.playlist_songs(results.suggested);
        self.library.playlist_songs(results.songs);
        self.search.borrow_mut().online = Some(results);
        self.show_found();
    }

    /// Searches for a text that is complete.
    pub fn search_for(self: &Rc<Self>, text: &str) {
        self.ui().set_query(text.into());
        self.look_up(text);
        let mut search = self.search.borrow_mut();
        (search.settled, search.before) = (true, None);
        drop(search);
        self.look_up_online(text);
        self.window.invoke_focus_search(text.len() as i32);
    }

    /// Lines with suggestions, without the one that says what is there already.
    fn suggestions(&self, query: &str) -> Vec<SharedString> {
        let mut search = self.search.borrow_mut();
        if search.settled || query.is_empty() {
            return Vec::new();
        }
        if let (Some(results), Some(online)) = (search.online, self.library.online())
            && online.state(results.suggested) == ListState::Ready
        {
            let lists = online.lists(results.suggested);
            let searches = lists.iter().filter(|id| online.is_search(**id));
            let titles = searches.filter_map(|id| self.library.playlist(*id)).map(|list| list.title);
            search.words = titles.map(|title| title.as_ref().into()).collect();
        }
        let same = |words: &str| words.to_lowercase() == query.to_lowercase();
        search.words.iter().filter(|words| !same(words)).take(SUGGESTIONS).cloned().collect()
    }

    /// The songs, and what must stand above them.
    fn is_there(&self, results: Results) -> bool {
        let Some(online) = self.library.online() else { return true };
        online.state(results.suggested) != ListState::Loading && !self.library.playlist_songs(results.songs).is_empty()
            || online.state(results.suggested) != ListState::Loading
                && online.state(results.songs) != ListState::Loading
    }

    fn with_more(&self, mut results: Results) -> Results {
        let mut search = self.search.borrow_mut();
        search.before = None;
        if results.all.is_none()
            && let Some(online) = self.library.online().filter(|_| !search.query.is_empty())
        {
            let all = online.find(&search.query);
            results.all = Some(all);
            search.online = Some(results);
            drop(search);
            self.library.playlist_songs(all);
        }
        results
    }

    /// Enter searches at once if typing has not rested yet, and otherwise takes the chosen line.
    fn found_enter(self: &Rc<Self>, play: bool) {
        let (query, online, moved, at) = {
            let search = self.search.borrow();
            (self.ui().get_query().trim().to_string(), search.online, search.moved, search.cursor)
        };
        let waits = self.library.online().is_some() && !query.is_empty() && !moved;
        match online {
            None if waits => {
                self.search.borrow_mut().settled = true;
                self.look_up_online(&query);
            }
            // The lines still belong to the search before.
            Some(results) if waits && !self.is_there(results) => {}
            _ => self.found_pick(at as i32, play),
        }
    }

    /// More has come from the online service.
    pub fn online_changed(self: &Rc<Self>) {
        let shows = {
            let search = self.search.borrow();
            search.online.is_some() || search.query.is_empty()
        };
        if self.ui().get_searching() && shows {
            self.show_found();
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
        self.show_found();
    }

    fn show_found(self: &Rc<Self>) {
        let (query, music, online, before, chosen) = {
            let search = self.search.borrow();
            let chosen = search.lines.row_data(search.cursor).filter(|_| search.moved);
            (search.query.clone(), search.local.clone(), search.online, search.before, chosen)
        };
        let here = online.filter(|results| self.is_there(*results));
        let here = here.map(|results| self.with_more(results));
        let query = query.as_str();
        let (mut lines, mut picks, mut arts, mut y) = (Vec::new(), Vec::new(), Vec::new(), 0.0);
        let mut push = |line: FindLine, pick: Pick| {
            arts.push(self.art_of(&pick));
            let height = match line.kind {
                0 => HEADING,
                7 => SUGGESTION,
                _ => LINE,
            };
            lines.push(FindLine { y, ..line });
            picks.push(pick);
            y += height;
        };
        let heading = |title: &str| FindLine { title: title.into(), ..FindLine::default() };
        let all = |count: usize, many: &str| FindLine {
            kind: 6,
            title: format!("Show all {}", text::count(count, many, many)).into(),
            ..FindLine::default()
        };

        for words in self.suggestions(query) {
            push(FindLine { kind: 7, title: words.clone(), ..FindLine::default() }, Pick::Suggestion(words));
        }
        let song_line = |song: &Song| FindLine {
            kind: 4,
            title: song.title.as_ref().into(),
            fill: self.fill_of(song.album),
            note: song.artist.as_ref().into(),
            more: if song.length.is_zero() { "".into() } else { text::clock(song.length).into() },
            ..FindLine::default()
        };
        let list_line = |list: &Playlist| FindLine {
            kind: 5,
            title: list.title.as_ref().into(),
            more: list_note(list).into(),
            fill: plate(list.bands.first()),
            playable: true,
            ..FindLine::default()
        };
        // Before anything is typed: what the service recommends on its front page.
        if let Some(online) = self.library.online().filter(|_| query.is_empty()) {
            for shelf in online.lists(online.home()).iter().take(SHELVES) {
                let songs = self.library.playlist_songs(*shelf);
                let lists = online.lists(*shelf);
                let Some(title) = self.library.playlist(*shelf).map(|shelf| shelf.title) else { continue };
                if songs.is_empty() && lists.is_empty() {
                    continue;
                }
                push(heading(&title), Pick::Nothing);
                let songs = songs.iter().filter_map(|id| self.library.song(*id));
                let songs = songs.map(|song| (song_line(&song), Pick::Song(song.id)));
                let lists = lists.iter().filter_map(|id| self.library.playlist(*id));
                let lists = lists.map(|list| (list_line(&list), Pick::Playlist(list.id)));
                songs.chain(lists).take(ON_SHELF).for_each(|(line, pick)| push(line, pick));
            }
        }
        let service = self.library.online().filter(|_| !query.is_empty());
        if let Some(online) = service {
            let shown = here.or(before);
            // Without songs the second answer decides whether nothing was found.
            let state = here.map_or(ListState::Loading, |results| {
                let songs = online.state(results.songs);
                results.all.filter(|_| songs == ListState::Ready).map_or(songs, |all| online.state(all))
            });
            let meant = shown.map_or_else(Default::default, |results| online.lists(results.suggested));
            let meant: Vec<PlaylistId> = meant.iter().copied().filter(|id| !online.is_search(*id)).collect();
            let (songs, lists) = shown.map_or_else(Default::default, |results| {
                let mut songs = self.library.playlist_songs(results.suggested).to_vec();
                let found = self.library.playlist_songs(results.songs);
                songs.extend(found.iter().filter(|song| !songs.contains(song)).copied().collect::<Vec<_>>());
                let Some(all) = results.all else { return (songs, Default::default()) };
                // Films and recordings of listeners come only if there is room.
                if online.state(results.songs) != ListState::Loading {
                    let more = self.library.playlist_songs(all);
                    songs.extend(more.iter().filter(|song| !songs.contains(song)).copied().collect::<Vec<_>>());
                }
                (songs, online.lists(all))
            });
            let nothing = songs.is_empty() && lists.is_empty() && meant.is_empty();
            push(
                heading(&match state {
                    ListState::Failed(problem) if nothing => text::list_problem(problem, online.name()),
                    ListState::Ready if nothing => format!("{} found nothing", online.name()),
                    // Results of the search before may stand below it.
                    ListState::Loading if here.is_none() => format!("Searching {}", online.name()),
                    _ => online.name().into(),
                }),
                Pick::Nothing,
            );
            for list in meant.iter().take(MEANT).filter_map(|id| self.library.playlist(*id)) {
                push(list_line(&list), Pick::Playlist(list.id));
            }
            for song in songs.iter().take(ONLINE_SONGS).filter_map(|id| self.library.song(*id)) {
                push(song_line(&song), Pick::Song(song.id));
            }
            if !songs.is_empty() {
                push(FindLine { kind: 6, title: "Show more songs".into(), ..FindLine::default() }, Pick::OnlineSongs);
            }
            let lists: Vec<PlaylistId> = lists.iter().copied().filter(|id| !meant.contains(id)).collect();
            if !lists.is_empty() {
                push(heading("Albums, artists and playlists"), Pick::Nothing);
            }
            for list in lists.iter().take(ONLINE_LISTS).filter_map(|id| self.library.playlist(*id)) {
                push(list_line(&list), Pick::Playlist(list.id));
            }
        }

        let own =
            |kind: &str| heading(&if service.is_some() { format!("{kind} on this computer") } else { kind.into() });
        let ids = &music.albums;
        if !ids.is_empty() {
            push(own("Albums"), Pick::Nothing);
            for album in ids.iter().take(EACH).filter_map(|id| self.library.album(*id)) {
                let line = FindLine {
                    kind: 2,
                    title: album.title.as_ref().into(),
                    note: album.artist.as_ref().into(),
                    more: text::number(album.year),
                    fill: self.fill_of(album.id),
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
            push(own("Songs"), Pick::Nothing);
            for song in ids.iter().take(EACH).filter_map(|id| self.library.song(*id)) {
                let line = FindLine {
                    kind: 4,
                    title: song.title.as_ref().into(),
                    fill: self.fill_of(song.album),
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
            push(own("Artists"), Pick::Nothing);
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
            push(own("Playlists"), Pick::Nothing);
            for list in ids.iter().take(EACH).filter_map(|id| self.library.playlist(*id)) {
                let line = FindLine {
                    kind: 5,
                    title: list.title.as_ref().into(),
                    more: text::count(list.songs as usize, "song", "songs").into(),
                    fill: plate(list.bands.first()),
                    playable: true,
                    ..FindLine::default()
                };
                push(line, Pick::Playlist(list.id));
            }
        }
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

        // Enter means the best result, not the first suggestion.
        let first = picks.iter().position(|pick| !matches!(pick, Pick::Nothing | Pick::Suggestion(_)));
        // More results move the lines; the one that the user chose stays chosen.
        let same = chosen.and_then(|old| {
            lines.iter().position(|line| line.kind == old.kind && line.title == old.title && line.note == old.note)
        });
        let cursor = same.or(first);
        let ui = self.ui();
        ui.set_found_nothing(if picks.is_empty() {
            slint::format!("Nothing is called {}. Try fewer letters.", query)
        } else {
            SharedString::new()
        });
        ui.set_found_height(y + 24.0);
        let mut search = self.search.borrow_mut();
        search.lines.set_vec(lines);
        (search.picks, search.arts) = (picks, arts);
        search.cursor = cursor.unwrap_or(0);
        ui.set_found_cursor(cursor.map_or(-1, |at| at as i32));
        drop(search);
        self.fill_found();
    }

    fn art_of(&self, pick: &Pick) -> Option<Art> {
        match pick {
            Pick::Album(album) => Some(Art::One(*album)),
            Pick::Song(song) => self.library.song(*song).map(|song| Art::One(song.album)),
            Pick::Artist(artist) => self.artist_art(*artist),
            Pick::Playlist(list) => self.library.playlist(*list).as_ref().and_then(Art::of_list),
            _ => None,
        }
    }

    /// Puts the covers that are there into the results, and asks for the others.
    pub fn fill_found(&self) {
        let search = self.search.borrow();
        let mut pictures = self.art.borrow_mut();
        let mut missing = Vec::new();
        for (at, art) in search.arts.iter().enumerate().filter(|(_, art)| art.is_some()) {
            let cover = pictures.find(Size::Thumb, *art, &mut missing);
            if let Some(mut line) = search.lines.row_data(at).filter(|line| line.cover != cover) {
                line.cover = cover;
                search.lines.set_row_data(at, line);
            }
        }
        pictures.ask(Asker::Search, Size::Thumb, missing);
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
            search.moved = true;
            self.ui().set_found_cursor(at);
        }
    }

    pub fn found_hover(&self, line: i32) {
        let mut search = self.search.borrow_mut();
        (search.cursor, search.moved) = (line.max(0) as usize, true);
        drop(search);
        self.ui().set_found_cursor(line);
    }

    /// Opens what a line stands for, or plays it. A song has nothing to open.
    pub fn found_pick(self: &Rc<Self>, line: i32, play: bool) {
        let Some(pick) = usize::try_from(line).ok().and_then(|at| self.search.borrow().picks.get(at).cloned()) else {
            return;
        };
        if let Pick::Suggestion(words) = &pick {
            return self.search_for(words);
        }
        let query = self.ui().get_query().trim().to_string();
        if !matches!(pick, Pick::Nothing) {
            self.close_search();
        }
        match pick {
            Pick::Nothing | Pick::Suggestion(_) => {}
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
        assert!(fits("me fl", "Let the menu float"));
        assert!(fits("", "anything"));
        assert!(!fits("loat", "Let the menu float"));
    }
}
