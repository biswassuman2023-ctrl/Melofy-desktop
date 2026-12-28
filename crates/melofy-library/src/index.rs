//! The whole library in memory, ready for the window: lists, details and search.
//!
//! An index never changes. After a change on the disk, a new one takes its place.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use melofy_api::{Album, AlbumId, Artist, ArtistId, Rgb, Song, SongId, Sort};
use melofy_content::color;
use melofy_content::names::is_disc_folder;
use melofy_content::text::{Texts, both, fold, search_words};

use crate::store::{AlbumKey, FolderRow, SongRow, Store};

const UNKNOWN_ARTIST: &str = "Unknown artist";
const VARIOUS: &str = "Various artists";

struct SongEntry {
    song: Song,
    file: PathBuf,
}

pub struct AlbumEntry {
    pub album: Album,
    pub songs: Arc<[SongId]>,
    /// Newest file date and newest arrival.
    pub modified: i64,
    added: i64,
    /// The colours fit to the files as they are now.
    pub has_look: bool,
}

struct ArtistEntry {
    artist: Artist,
    albums: Arc<[AlbumId]>,
}

#[derive(Default)]
pub struct Index {
    /// In the order of `songs(RecentlyAdded)`: newest album first, each by disc and track.
    songs: Vec<SongEntry>,
    song_at: HashMap<SongId, u32>,
    song_texts: Texts,
    /// Newest first.
    albums: Vec<AlbumEntry>,
    album_at: HashMap<AlbumId, u32>,
    album_texts: Texts,
    /// By name.
    artists: Vec<ArtistEntry>,
    artist_at: HashMap<ArtistId, u32>,
    artist_texts: Texts,
    song_order: [OnceLock<Arc<[SongId]>>; 4],
    album_order: [OnceLock<Arc<[AlbumId]>>; 4],
}

/// Songs that belong together, before they have numbers.
struct Group {
    title: Arc<str>,
    artist: Option<Arc<str>>,
    songs: Vec<SongRow>,
}

impl Index {
    /// Reads everything and gives new albums and artists their identifiers.
    pub fn load(store: &mut Store) -> rusqlite::Result<Self> {
        let folders: HashMap<i64, FolderRow> = store.folders()?.into_iter().map(|f| (f.id, f)).collect();
        let mut groups: HashMap<String, Group> = HashMap::new();
        for row in store.songs()? {
            let Some(folder) = folders.get(&row.folder) else { continue };
            let (key, title) = album_of(&row, folder);
            let group = groups.entry(key).or_insert_with(|| Group {
                title: title.into(),
                artist: row.data.album_artist.as_deref().map(Arc::from),
                songs: Vec::new(),
            });
            group.songs.push(row);
        }

        let mut album_keys: HashMap<String, AlbumKey> = store.album_keys()?.into_iter().collect();
        let mut artist_keys: HashMap<String, u32> = store.artist_keys()?.into_iter().collect();
        let mut groups: Vec<(String, Group)> = groups.into_iter().collect();
        let names: Vec<Arc<str>> = groups.iter().map(|(_, group)| owner(group)).collect();
        store.change(|change| {
            for ((key, _), name) in groups.iter().zip(&names) {
                if !album_keys.contains_key(key) {
                    let id = change.new_album(key)?;
                    let nothing = Rgb(0, 0, 0);
                    album_keys.insert(key.clone(), AlbumKey { id, look_of: None, spine: nothing, ink: nothing });
                }
                let artist = fold(name);
                if let Entry::Vacant(place) = artist_keys.entry(artist) {
                    let id = change.new_artist(place.key())?;
                    place.insert(id);
                }
            }
            Ok(())
        })?;

        let mut made: Vec<(AlbumEntry, Vec<SongRow>)> = Vec::with_capacity(groups.len());
        for ((key, group), artist) in groups.drain(..).zip(names) {
            let (Some(known), Some(artist_id)) = (album_keys.get(&key), artist_keys.get(&fold(&artist))) else {
                continue;
            };
            let mut songs = group.songs;
            songs.sort_by(|a, b| {
                let place = |row: &SongRow| (row.data.disc, row.data.track == 0, row.data.track);
                place(a).cmp(&place(b)).then_with(|| a.data.path.cmp(&b.data.path))
            });
            let modified = songs.iter().map(|row| row.data.modified).max().unwrap_or(0);
            let has_look = known.look_of == Some(modified);
            let (spine, on_spine) = match known.look_of {
                Some(_) => (known.spine, known.ink),
                None => color::spine(color::from_name(&key), 5.3),
            };
            let entry = AlbumEntry {
                album: Album {
                    id: AlbumId(known.id),
                    title: group.title,
                    artist,
                    artist_id: ArtistId(*artist_id),
                    year: songs.iter().map(|row| row.data.year).max().unwrap_or(0),
                    songs: songs.len() as u32,
                    spine,
                    on_spine,
                },
                songs: songs.iter().map(|row| SongId(row.id)).collect(),
                modified,
                added: songs.iter().map(|row| row.added).max().unwrap_or(0),
                has_look,
            };
            made.push((entry, songs));
        }
        made.sort_by(|(a, _), (b, _)| b.added.cmp(&a.added).then_with(|| b.album.id.cmp(&a.album.id)));
        Ok(Self::arrange(made, &folders))
    }

    fn arrange(made: Vec<(AlbumEntry, Vec<SongRow>)>, folders: &HashMap<i64, FolderRow>) -> Self {
        let mut index = Self::default();
        let mut artists: HashMap<ArtistId, (Arc<str>, Vec<(u16, AlbumId)>)> = HashMap::new();
        for (entry, rows) in made {
            let album = &entry.album;
            for row in rows {
                let Some(folder) = folders.get(&row.folder) else { continue };
                let artist = row.data.artist.map_or_else(|| album.artist.clone(), Arc::from);
                index.song_texts.push_with(|out| out.extend([&row.data.title, " ", &*artist]));
                index.song_at.insert(SongId(row.id), index.songs.len() as u32);
                index.songs.push(SongEntry {
                    song: Song {
                        id: SongId(row.id),
                        title: row.data.title.into(),
                        artist,
                        album: album.id,
                        album_title: album.title.clone(),
                        track: row.data.track,
                        length: row.data.length,
                        playable: true,
                    },
                    file: folder.path.join(row.data.path.replace('/', "\\")),
                });
            }
            index.album_texts.push_with(|out| out.extend([&*album.title, " ", &*album.artist]));
            index.album_at.insert(album.id, index.albums.len() as u32);
            let owner = artists.entry(album.artist_id).or_insert_with(|| (album.artist.clone(), Vec::new()));
            owner.1.push((album.year, album.id));
            index.albums.push(entry);
        }
        for (id, (name, mut albums)) in artists {
            // Newest first, as on the shelf; albums of the same year stay as they arrived.
            albums.sort_by_key(|(year, _)| std::cmp::Reverse(*year));
            index.artists.push(ArtistEntry {
                artist: Artist { id, name, albums: albums.len() as u32 },
                albums: albums.into_iter().map(|(_, id)| id).collect(),
            });
        }
        index.artists.sort_by_cached_key(|entry| (sort_text(&entry.artist.name), entry.artist.id));
        for (at, entry) in index.artists.iter().enumerate() {
            index.artist_at.insert(entry.artist.id, at as u32);
            index.artist_texts.push(&entry.artist.name);
        }
        index
    }

    pub fn albums(&self) -> &[AlbumEntry] {
        &self.albums
    }

    pub fn song(&self, id: SongId) -> Option<&Song> {
        Some(&self.songs[*self.song_at.get(&id)? as usize].song)
    }

    pub fn file(&self, id: SongId) -> Option<&Path> {
        Some(&self.songs[*self.song_at.get(&id)? as usize].file)
    }

    pub fn album(&self, id: AlbumId) -> Option<&AlbumEntry> {
        Some(&self.albums[*self.album_at.get(&id)? as usize])
    }

    pub fn artist(&self, id: ArtistId) -> Option<&Artist> {
        Some(&self.artists[*self.artist_at.get(&id)? as usize].artist)
    }

    pub fn artist_albums(&self, id: ArtistId) -> Arc<[AlbumId]> {
        self.artist_at.get(&id).map_or_else(|| Arc::from([]), |at| self.artists[*at as usize].albums.clone())
    }

    pub fn list_songs(&self, filter: &str, sort: Sort) -> Arc<[SongId]> {
        let order = self.song_order[sort as usize].get_or_init(|| {
            let mut ids: Vec<SongId> = self.songs.iter().map(|entry| entry.song.id).collect();
            let at = |id: &SongId| &self.songs[self.song_at[id] as usize].song;
            match sort {
                Sort::RecentlyAdded => {}
                Sort::Title => ids.sort_by_cached_key(|id| sort_text(&at(id).title)),
                Sort::Artist => ids.sort_by_cached_key(|id| sort_text(&at(id).artist)),
                Sort::Year => ids.sort_by_cached_key(|id| {
                    std::cmp::Reverse(self.album(at(id).album).map_or(0, |entry| entry.album.year))
                }),
            }
            ids.into()
        });
        filtered(order, &self.song_texts, filter, |id| self.song_at[id] as usize)
    }

    pub fn list_albums(&self, filter: &str, sort: Sort) -> Arc<[AlbumId]> {
        let order = self.album_order[sort as usize].get_or_init(|| {
            let mut ids: Vec<AlbumId> = self.albums.iter().map(|entry| entry.album.id).collect();
            let at = |id: &AlbumId| &self.albums[self.album_at[id] as usize].album;
            match sort {
                Sort::RecentlyAdded => {}
                Sort::Title => ids.sort_by_cached_key(|id| sort_text(&at(id).title)),
                Sort::Artist => {
                    ids.sort_by_cached_key(|id| (sort_text(&at(id).artist), std::cmp::Reverse(at(id).year)))
                }
                Sort::Year => ids.sort_by_cached_key(|id| std::cmp::Reverse(at(id).year)),
            }
            ids.into()
        });
        filtered(order, &self.album_texts, filter, |id| self.album_at[id] as usize)
    }

    pub fn list_artists(&self, filter: &str) -> Arc<[ArtistId]> {
        let all: Arc<[ArtistId]> = self.artists.iter().map(|entry| entry.artist.id).collect();
        filtered(&all, &self.artist_texts, filter, |id| self.artist_at[id] as usize)
    }
}

/// What of `order` contains every word of the filter.
fn filtered<T: Copy>(order: &Arc<[T]>, texts: &Texts, filter: &str, place: impl Fn(&T) -> usize) -> Arc<[T]> {
    let words = search_words(filter);
    if words.is_empty() {
        return order.clone();
    }
    let mut keep = vec![true; texts.len()];
    for word in &words {
        let mut hits = vec![false; texts.len()];
        texts.find(word, |at| hits[at] = true);
        both(&mut keep, &hits);
    }
    order.iter().filter(|id| keep[place(id)]).copied().collect()
}

/// "The Lamps" stands under L, as in a record shop.
fn sort_text(text: &str) -> String {
    let folded = fold(text);
    match folded.strip_prefix("the ") {
        Some(rest) if !rest.trim().is_empty() => rest.into(),
        _ => folded,
    }
}

/// Which album a song belongs to: a key that stays the same, and the title to show.
///
/// Two albums called "Greatest Hits" are kept apart by their album artist. Where that is missing,
/// the folder decides, because a collection of many artists usually lies in one.
fn album_of(row: &SongRow, folder: &FolderRow) -> (String, String) {
    let place = || {
        let mut parts: Vec<&str> = row.data.path.split('/').collect();
        parts.pop();
        if parts.last().is_some_and(|name| is_disc_folder(name)) {
            parts.pop();
        }
        parts
    };
    match (&row.data.album, &row.data.album_artist) {
        (Some(album), Some(artist)) => (format!("tags\n{}\n{}", fold(album), fold(artist)), album.clone()),
        (Some(album), None) => (format!("place\n{}\n{}\n{}", folder.id, place().join("/"), fold(album)), album.clone()),
        (None, _) => {
            let place = place();
            let own = || folder.path.file_name().map(|name| name.to_string_lossy().into_owned());
            let name = place.last().map(|name| (*name).to_owned()).or_else(own);
            (format!("folder\n{}\n{}", folder.id, place.join("/")), name.unwrap_or_else(|| "Songs".into()))
        }
    }
}

/// The name on the spine.
fn owner(group: &Group) -> Arc<str> {
    if let Some(artist) = &group.artist {
        return artist.clone();
    }
    let mut names = group.songs.iter().filter_map(|row| row.data.artist.as_deref());
    let Some(first) = names.next() else { return UNKNOWN_ARTIST.into() };
    let same = fold(first);
    if names.all(|name| fold(name) == same) { first.into() } else { VARIOUS.into() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::SongData;
    use std::time::{Duration, Instant};

    /// The size Melofy is built for. The limits are generous, because tests also run unoptimised
    /// and beside other work; they catch a step that grows with the square of the library.
    #[test]
    fn fifty_thousand_songs() {
        let file = std::env::temp_dir().join(format!("melofy-index-{}.db", std::process::id()));
        let mut store = Store::open(&file).unwrap();
        store.add_folder("D:\\Music").unwrap();
        let folder = store.folders().unwrap()[0].id;
        store
            .change(|change| {
                (0..50_000_u32).try_for_each(|n| {
                    let (album, track) = (n / 12, n % 12 + 1);
                    let song = SongData {
                        path: format!("{album}/{track}.flac"),
                        modified: i64::from(album),
                        title: format!("Song {n}"),
                        artist: Some(format!("Artist {}", album / 4)),
                        album: Some(format!("Album {album}")),
                        track: track as u16,
                        ..SongData::default()
                    };
                    change.write(folder, &song, 1_000_000)
                })
            })
            .unwrap();
        let start = Instant::now();
        let index = Index::load(&mut store).unwrap();
        let loaded = start.elapsed();
        let start = Instant::now();
        // 4999, 14999, 24999, 34999, 44999 and 49990 to 49999.
        assert_eq!(index.list_songs("song 4999 artist", Sort::Title).len(), 15);
        let first = start.elapsed();
        let start = Instant::now();
        assert_eq!(index.list_songs("song 49999", Sort::Title).len(), 1);
        println!("load {loaded:?}, first search with sorting {first:?}, next search {:?}", start.elapsed());
        assert_eq!((index.list_songs("", Sort::Artist).len(), index.albums().len()), (50_000, 4167));
        assert!(loaded < Duration::from_secs(20) && first < Duration::from_secs(5));
        let ids = index.list_albums("", Sort::Title);
        drop(index);
        assert_eq!(Index::load(&mut store).unwrap().list_albums("", Sort::Title), ids);
        drop(store);
        for end in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{end}", file.display()));
        }
    }
}
