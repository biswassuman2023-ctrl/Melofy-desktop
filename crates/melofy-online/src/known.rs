//! What is known of the service until now. Numbers are given out in the order in which things are
//! first seen and stay valid until the program ends.

use std::collections::HashMap;
use std::hash::Hash;
use std::sync::Arc;
use std::time::Instant;

use melofy_api::*;
use melofy_content::color;
use melofy_provider_api::{Item, ItemId, ItemKind, Page};
use melofy_providers::youtube::Filter;

/// The contrast of names on a spine, as in the local library.
const CONTRAST: f32 = 5.3;

/// What a list is on the service.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Content {
    Home,
    Search(String, Filter),
    Item(ItemId),
}

struct KnownSong {
    item: Item,
    cover: AlbumId,
    problem: Option<Problem>,
}

struct KnownCover {
    artwork: Option<ItemId>,
    title: Arc<str>,
    artist: Arc<str>,
    colour: Rgb,
}

struct KnownList {
    content: Content,
    /// The picture the service shows for it.
    cover: Option<AlbumId>,
    title: Arc<str>,
    note: Arc<str>,
    rows: Rows,
    /// `None` until somebody wants to see what is inside.
    state: Option<ListState>,
    read: Option<Instant>,
}

/// Songs and lists of one list, each in the order of the service.
#[derive(Clone, Default)]
pub struct Rows {
    pub songs: Arc<[SongId]>,
    pub lists: Arc<[PlaylistId]>,
}

#[derive(Default)]
pub struct Known {
    songs: Numbered<ItemId, KnownSong>,
    covers: Numbered<(Option<ItemId>, String), KnownCover>,
    lists: Numbered<Content, KnownList>,
}

/// Things with a number, found by number or by name.
struct Numbered<K, V> {
    all: Vec<V>,
    numbers: HashMap<K, u32>,
}

impl<K, V> Default for Numbered<K, V> {
    fn default() -> Self {
        Self { all: Vec::new(), numbers: HashMap::new() }
    }
}

impl<K: Hash + Eq, V> Numbered<K, V> {
    fn get(&self, id: u32) -> Option<&V> {
        self.all.get((id & !ONLINE) as usize)
    }

    fn get_mut(&mut self, id: u32) -> Option<&mut V> {
        self.all.get_mut((id & !ONLINE) as usize)
    }

    fn number(&mut self, key: K, new: impl FnOnce() -> V) -> u32 {
        *self.numbers.entry(key).or_insert_with(|| {
            self.all.push(new());
            (self.all.len() - 1) as u32 | ONLINE
        })
    }
}

impl Known {
    pub fn list(&mut self, content: Content, title: &str, note: &str) -> PlaylistId {
        let new = || KnownList {
            content: content.clone(),
            cover: None,
            title: title.into(),
            note: note.into(),
            rows: Rows::default(),
            state: None,
            read: None,
        };
        PlaylistId(self.lists.number(content.clone(), new))
    }

    pub fn song_number(&mut self, item: Item) -> SongId {
        let title = item.album.clone().unwrap_or_else(|| item.title.clone());
        let artist = item.artist.clone().unwrap_or_default();
        let cover = self.cover_number(item.artwork.clone(), &title, &artist);
        let id = item.id.clone();
        let number = self.songs.number(id, || KnownSong { item: item.clone(), cover, problem: None });
        // Some lists say less about a song than others. What was known once is kept.
        if let Some(song) = self.songs.get_mut(number) {
            let old = &mut song.item;
            old.artist = old.artist.take().or(item.artist);
            old.duration = old.duration.or(item.duration);
            if old.artwork.is_none() || (old.album.is_none() && item.album.is_some()) {
                old.artwork = item.artwork.or(old.artwork.take());
                old.album = item.album.or(old.album.take());
                song.cover = cover;
            }
        }
        SongId(number)
    }

    fn cover_number(&mut self, artwork: Option<ItemId>, title: &str, artist: &str) -> AlbumId {
        AlbumId(self.covers.number((artwork.clone(), title.into()), || KnownCover {
            artwork,
            colour: color::from_name(title),
            title: title.into(),
            artist: artist.into(),
        }))
    }

    fn list_number(&mut self, item: Item) -> PlaylistId {
        let cover = item.artwork.clone().map(|artwork| self.cover_number(Some(artwork), &item.title, ""));
        let by = item.artist.unwrap_or_default();
        let kind = match item.kind {
            ItemKind::Album => "Album",
            ItemKind::Artist => "Artist",
            ItemKind::Playlist => "Playlist",
            ItemKind::Folder | ItemKind::Track => "",
        };
        let note = if by.is_empty() || kind.is_empty() { kind.into() } else { format!("{kind}, {by}") };
        let id = self.list(Content::Item(item.id), &item.title, &note);
        if let Some(list) = self.lists.get_mut(id.0) {
            list.cover = list.cover.or(cover);
        }
        id
    }

    /// Adds a page to a list. The first page replaces what was there.
    pub fn add_page(&mut self, id: PlaylistId, page: Page, first: bool) {
        let (mut songs, mut lists) = (Vec::new(), Vec::new());
        for item in page.items {
            match item.kind {
                ItemKind::Track => songs.push(self.song_number(item)),
                _ => lists.push(self.list_number(item)),
            }
        }
        let Some(list) = self.lists.get_mut(id.0) else { return };
        if !first {
            songs.splice(0..0, list.rows.songs.iter().copied());
            lists.splice(0..0, list.rows.lists.iter().copied());
        }
        list.rows = Rows { songs: songs.into(), lists: lists.into() };
        list.read = Some(Instant::now());
    }

    pub fn rows(&self, id: PlaylistId) -> Rows {
        self.lists.get(id.0).map_or_else(Rows::default, |list| list.rows.clone())
    }

    pub fn content(&self, id: PlaylistId) -> Option<Content> {
        self.lists.get(id.0).map(|list| list.content.clone())
    }

    /// `None` if nobody has asked for the contents yet.
    pub fn loaded(&self, id: PlaylistId) -> Option<(ListState, Option<Instant>)> {
        let list = self.lists.get(id.0)?;
        Some((list.state?, list.read))
    }

    pub fn state(&self, id: PlaylistId) -> ListState {
        self.lists.get(id.0).and_then(|list| list.state).unwrap_or(ListState::Loading)
    }

    pub fn set_state(&mut self, id: PlaylistId, state: ListState) {
        if let Some(list) = self.lists.get_mut(id.0) {
            list.state = Some(state);
        }
    }

    pub fn is_search(&self, id: PlaylistId) -> bool {
        self.lists.get(id.0).is_some_and(|list| matches!(list.content, Content::Search(..)))
    }

    pub fn playlist(&self, id: PlaylistId) -> Option<Playlist> {
        let list = self.lists.get(id.0)?;
        let songs = list.rows.songs.len() as u32;
        Some(Playlist {
            id,
            title: list.title.clone(),
            songs,
            bands: vec![color::from_name(&list.title)],
            covers: list.cover.into_iter().chain(self.first_covers(&list.rows.songs)).take(1).collect(),
            note: if list.note.is_empty() && songs == 0 { " ".into() } else { list.note.clone() },
        })
    }

    fn first_covers(&self, songs: &[SongId]) -> Option<AlbumId> {
        songs.first().and_then(|id| self.songs.get(id.0)).map(|song| song.cover)
    }

    pub fn song(&self, id: SongId) -> Option<Song> {
        let song = self.songs.get(id.0)?;
        let item = &song.item;
        Some(Song {
            id,
            title: item.title.as_str().into(),
            artist: item.artist.as_deref().unwrap_or_default().into(),
            album: song.cover,
            album_title: item.album.as_deref().unwrap_or_default().into(),
            track: item.track_number.and_then(|n| n.try_into().ok()).unwrap_or(0),
            length: item.duration.unwrap_or_default(),
            playable: true,
        })
    }

    pub fn song_item(&self, id: SongId) -> Option<ItemId> {
        self.songs.get(id.0).map(|song| song.item.id.clone())
    }

    pub fn problem(&self, id: SongId) -> Option<Problem> {
        self.songs.get(id.0)?.problem
    }

    pub fn set_problem(&mut self, id: SongId, problem: Option<Problem>) {
        if let Some(song) = self.songs.get_mut(id.0) {
            song.problem = problem;
        }
    }

    pub fn album(&self, id: AlbumId) -> Option<Album> {
        let cover = self.covers.get(id.0)?;
        let (spine, on_spine) = color::spine(cover.colour, CONTRAST);
        Some(Album {
            id,
            title: cover.title.clone(),
            artist: cover.artist.clone(),
            artist_id: ArtistId(ONLINE),
            year: 0,
            songs: 0,
            spine,
            on_spine,
        })
    }

    pub fn artwork(&self, id: AlbumId) -> Option<ItemId> {
        self.covers.get(id.0)?.artwork.clone()
    }

    pub fn set_colour(&mut self, id: AlbumId, colour: Rgb) {
        if let Some(cover) = self.covers.get_mut(id.0) {
            cover.colour = colour;
        }
    }
}
