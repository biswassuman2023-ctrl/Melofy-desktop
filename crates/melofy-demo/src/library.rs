//! The generated library: 50,000 songs in 4,000 albums.
//!
//! Album ID 0 is the newest, and songs are numbered in album order. This makes the lists for
//! "recently added" and the songs of an album simple ranges.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use melofy_api::{
    Album, AlbumId, Artist, ArtistId, Cover, Library, Lyrics, Playlist, PlaylistId, Rgb, Song, SongId, Sort,
};

use crate::cover::{self, Design};
use crate::featured::FEATURED;
use crate::playlists::{self, List};
use crate::rng::Rng;
use crate::songs;
use crate::text::{Texts, both, search_words};
use crate::titles::{self, OTHERS, Tongue};
use crate::{color, verses};

pub const SONGS: usize = 50_000;
pub const ALBUMS: usize = 4_000;
pub const ARTISTS: usize = 1_500;
pub const PLAYLISTS: usize = 40;

/// Any fixed number does; this one is the day of the brief.
const SEED: u64 = 20_261_227;

struct AlbumRow {
    first_song: u32,
    artist: u16,
    year: u16,
    design: Design,
    spine: Rgb,
    on_spine: Rgb,
}

pub struct DemoLibrary {
    songs_folder: Option<PathBuf>,
    albums: Vec<AlbumRow>,
    album_titles: Texts,
    song_titles: Texts,
    /// Whole seconds.
    lengths: Vec<u16>,
    artists: Texts,
    /// Albums of all artists, one after another; `by_artist_ends` tells where each artist stops.
    by_artist: Vec<AlbumId>,
    by_artist_ends: Vec<u32>,
    playlists: Vec<List>,
    album_order: [OnceLock<Arc<[AlbumId]>>; 4],
    song_order: [OnceLock<Arc<[SongId]>>; 4],
    artist_order: OnceLock<Arc<[ArtistId]>>,
}

impl DemoLibrary {
    /// `songs_folder` is where `write_songs` puts its files. Without it nothing is playable.
    pub fn new(songs_folder: Option<&Path>) -> Self {
        let mut rng = Rng::new(SEED);
        let (artists, tongues) = make_artists(&mut rng);
        let owners = deal_albums(&artists, &mut rng);
        let counts = song_counts(&mut rng);

        let mut album_titles = Texts::with_capacity(ALBUMS, ALBUMS * 24);
        let mut song_titles = Texts::with_capacity(SONGS, SONGS * 28);
        let mut lengths = Vec::with_capacity(SONGS);
        let mut albums = Vec::with_capacity(ALBUMS);
        let mut used = HashSet::with_capacity(ALBUMS);
        let mut looks = cover::Designer::new();
        for id in 0..ALBUMS {
            let tongue = tongues[usize::from(owners[id])];
            let first_song = song_titles.len() as u32;
            let featured = FEATURED.get(id);
            let year = match featured {
                Some(f) => {
                    album_titles.push(f.title);
                    f.year
                }
                None => {
                    if !push_unused(&mut album_titles, &mut used, |out| titles::album(tongue, &mut rng, out)) {
                        // Two albums may share a name, as they do in real libraries.
                        album_titles.push_with(|out| titles::album(tongue, &mut rng, out));
                    }
                    // Two draws, the later one counts: more new albums than old ones.
                    (1961 + rng.below(66).max(rng.below(66))) as u16
                }
            };
            let (design, spine, on_spine) = match featured.and_then(|f| f.look) {
                Some((family, palette, spine)) => {
                    let spine = color::hex(spine);
                    (looks.fixed(family, palette), spine, color::spine(spine, 4.5).1)
                }
                None => {
                    let design = looks.next(&mut rng);
                    let (spine, text) = color::spine(design.palette.by_strength()[0], rng.range(5.3, 8.5));
                    (design, spine, text)
                }
            };
            let known = featured.map_or(&[][..], |f| f.titles);
            for track in 0..usize::from(counts[id]) {
                match known.get(track) {
                    Some(title) => song_titles.push(title),
                    None => song_titles.push_with(|out| titles::song(tongue, &mut rng, out)),
                }
                lengths.push(song_length(&mut rng, counts[id]));
            }
            albums.push(AlbumRow { first_song, artist: owners[id], year, design, spine, on_spine });
        }
        for made in songs::MADE {
            lengths[made.song.0 as usize] = made.seconds;
        }
        album_titles.shrink();
        song_titles.shrink();

        let (by_artist, by_artist_ends) = group_by_artist(&albums);
        Self {
            songs_folder: songs_folder.map(Path::to_path_buf),
            albums,
            album_titles,
            song_titles,
            lengths,
            artists,
            by_artist,
            by_artist_ends,
            playlists: playlists::make(SONGS, &mut rng),
            album_order: Default::default(),
            song_order: Default::default(),
            artist_order: OnceLock::new(),
        }
    }

    /// Family, palette and seed of a cover, for contact sheets and tests.
    pub fn design(&self, id: AlbumId) -> Option<Design> {
        Some(self.albums.get(id.0 as usize)?.design)
    }

    fn song_range(&self, album: usize) -> std::ops::Range<u32> {
        let end = self.albums.get(album + 1).map_or(SONGS as u32, |next| next.first_song);
        self.albums[album].first_song..end
    }

    fn album_of(&self, song: u32) -> usize {
        self.albums.partition_point(|a| a.first_song <= song) - 1
    }

    fn album_order(&self, sort: Sort) -> &Arc<[AlbumId]> {
        self.album_order[slot(sort)].get_or_init(|| {
            let mut ids: Vec<u32> = (0..ALBUMS as u32).collect();
            let row = |id: &u32| &self.albums[*id as usize];
            let title = |id: &u32| self.album_titles.folded(*id as usize);
            let artist = |id: &u32| self.artists.folded(usize::from(row(id).artist));
            match sort {
                Sort::RecentlyAdded => {}
                Sort::Title => ids.sort_by(|a, b| title(a).cmp(title(b))),
                Sort::Artist => ids.sort_by(|a, b| artist(a).cmp(artist(b)).then(row(a).year.cmp(&row(b).year))),
                Sort::Year => ids.sort_by(|a, b| row(b).year.cmp(&row(a).year).then_with(|| title(a).cmp(title(b)))),
            }
            ids.into_iter().map(AlbumId).collect()
        })
    }

    fn song_order(&self, sort: Sort) -> &Arc<[SongId]> {
        self.song_order[slot(sort)].get_or_init(|| match sort {
            Sort::RecentlyAdded => (0..SONGS as u32).map(SongId).collect(),
            Sort::Title => {
                let mut ids: Vec<u32> = (0..SONGS as u32).collect();
                let title = |id: u32| self.song_titles.folded(id as usize);
                ids.sort_unstable_by(|a, b| title(*a).cmp(title(*b)).then(a.cmp(b)));
                ids.into_iter().map(SongId).collect()
            }
            // Whole albums in the order of the albums.
            Sort::Artist | Sort::Year => {
                let albums = self.album_order(sort).iter();
                let ids: Vec<SongId> = albums.flat_map(|a| self.song_range(a.0 as usize)).map(SongId).collect();
                ids.into()
            }
        })
    }

    /// For each word of the filter, whether each artist's name contains it.
    fn artist_hits(&self, word: &str) -> Vec<bool> {
        let mut hits = vec![false; self.artists.len()];
        self.artists.find(word, |i| hits[i] = true);
        hits
    }

    fn open_file(&self, id: SongId) -> Option<PathBuf> {
        songs::existing_file(self.songs_folder.as_deref()?, id)
    }
}

impl Library for DemoLibrary {
    fn albums(&self, filter: &str, sort: Sort) -> Arc<[AlbumId]> {
        let order = self.album_order(sort);
        let words = search_words(filter);
        if words.is_empty() {
            return order.clone();
        }
        let mut keep = vec![true; ALBUMS];
        for word in &words {
            let artists = self.artist_hits(word);
            let mut hits: Vec<bool> = self.albums.iter().map(|a| artists[usize::from(a.artist)]).collect();
            self.album_titles.find(word, |i| hits[i] = true);
            both(&mut keep, &hits);
        }
        order.iter().copied().filter(|id| keep[id.0 as usize]).collect()
    }

    fn songs(&self, filter: &str, sort: Sort) -> Arc<[SongId]> {
        let order = self.song_order(sort);
        let words = search_words(filter);
        if words.is_empty() {
            return order.clone();
        }
        let mut keep = vec![true; SONGS];
        for word in &words {
            let artists = self.artist_hits(word);
            let mut hits = vec![false; SONGS];
            for (i, album) in self.albums.iter().enumerate() {
                if artists[usize::from(album.artist)] {
                    let range = self.song_range(i);
                    hits[range.start as usize..range.end as usize].fill(true);
                }
            }
            self.song_titles.find(word, |i| hits[i] = true);
            both(&mut keep, &hits);
        }
        order.iter().copied().filter(|id| keep[id.0 as usize]).collect()
    }

    fn artists(&self, filter: &str) -> Arc<[ArtistId]> {
        let order = self.artist_order.get_or_init(|| {
            let mut ids: Vec<u32> = (0..self.artists.len() as u32).collect();
            ids.sort_by(|a, b| self.artists.folded(*a as usize).cmp(self.artists.folded(*b as usize)));
            ids.into_iter().map(ArtistId).collect()
        });
        let words = search_words(filter);
        if words.is_empty() {
            return order.clone();
        }
        let mut keep = vec![true; self.artists.len()];
        words.iter().for_each(|word| both(&mut keep, &self.artist_hits(word)));
        order.iter().copied().filter(|id| keep[id.0 as usize]).collect()
    }

    fn playlists(&self, filter: &str) -> Arc<[PlaylistId]> {
        let words = search_words(filter);
        let mut titles = Texts::default();
        self.playlists.iter().for_each(|p| titles.push(p.title));
        let all = 0..self.playlists.len();
        all.filter(|i| words.iter().all(|w| titles.folded(*i).contains(w.as_str())))
            .map(|i| PlaylistId(i as u32))
            .collect()
    }

    fn album(&self, id: AlbumId) -> Option<Album> {
        let index = id.0 as usize;
        let row = self.albums.get(index)?;
        Some(Album {
            id,
            title: self.album_titles.get(index),
            artist: self.artists.get(usize::from(row.artist)),
            artist_id: ArtistId(u32::from(row.artist)),
            year: row.year,
            songs: self.song_range(index).len() as u32,
            spine: row.spine,
            on_spine: row.on_spine,
        })
    }

    fn song(&self, id: SongId) -> Option<Song> {
        let index = id.0 as usize;
        let seconds = *self.lengths.get(index)?;
        let album = self.album_of(id.0);
        let row = &self.albums[album];
        Some(Song {
            id,
            title: self.song_titles.get(index),
            artist: self.artists.get(usize::from(row.artist)),
            album: AlbumId(album as u32),
            album_title: self.album_titles.get(album),
            track: (id.0 - row.first_song + 1) as u16,
            length: Duration::from_secs(u64::from(seconds)),
            playable: self.open_file(id).is_some(),
        })
    }

    fn artist(&self, id: ArtistId) -> Option<Artist> {
        let index = id.0 as usize;
        if index >= self.artists.len() {
            return None;
        }
        Some(Artist { id, name: self.artists.get(index), albums: self.artist_albums(id).len() as u32 })
    }

    fn playlist(&self, id: PlaylistId) -> Option<Playlist> {
        let list = self.playlists.get(id.0 as usize)?;
        let (mut bands, mut covers) = (Vec::<Rgb>::with_capacity(4), Vec::with_capacity(4));
        for song in list.songs.iter() {
            let album = self.album_of(song.0);
            let spine = self.albums[album].spine;
            if !bands.contains(&spine) {
                bands.push(spine);
                covers.push(AlbumId(album as u32));
            }
            if bands.len() == 4 {
                break;
            }
        }
        let (title, songs) = (Arc::from(list.title), list.songs.len() as u32);
        Some(Playlist { id, title, songs, bands, covers, note: Arc::default() })
    }

    fn album_songs(&self, id: AlbumId) -> Arc<[SongId]> {
        if id.0 as usize >= ALBUMS {
            return Arc::default();
        }
        self.song_range(id.0 as usize).map(SongId).collect()
    }

    fn playlist_songs(&self, id: PlaylistId) -> Arc<[SongId]> {
        self.playlists.get(id.0 as usize).map_or_else(Arc::default, |list| list.songs.clone())
    }

    fn artist_albums(&self, id: ArtistId) -> Arc<[AlbumId]> {
        let index = id.0 as usize;
        let Some(end) = self.by_artist_ends.get(index) else { return Arc::default() };
        let start = if index == 0 { 0 } else { self.by_artist_ends[index - 1] };
        Arc::from(&self.by_artist[start as usize..*end as usize])
    }

    fn cover(&self, id: AlbumId, side: u32) -> Option<Cover> {
        cover::draw(&self.design(id)?, side)
    }

    fn lyrics(&self, id: SongId) -> Option<Arc<Lyrics>> {
        verses::lyrics(id)
    }

    fn file(&self, id: SongId) -> Option<PathBuf> {
        self.open_file(id)
    }
}

fn slot(sort: Sort) -> usize {
    match sort {
        Sort::RecentlyAdded => 0,
        Sort::Title => 1,
        Sort::Artist => 2,
        Sort::Year => 3,
    }
}

/// Adds a generated name that is not in `used` yet. After some tries it gives up and adds nothing.
fn push_unused(texts: &mut Texts, used: &mut HashSet<Box<str>>, mut write: impl FnMut(&mut String)) -> bool {
    for _ in 0..20 {
        texts.push_with(&mut write);
        if used.insert(texts.folded(texts.len() - 1).into()) {
            return true;
        }
        texts.pop();
    }
    false
}

/// Artists of the featured albums first, then invented ones.
fn make_artists(rng: &mut Rng) -> (Texts, Vec<Tongue>) {
    let mut names = Texts::with_capacity(ARTISTS, ARTISTS * 24);
    let mut tongues = Vec::with_capacity(ARTISTS);
    let mut used = HashSet::with_capacity(ARTISTS);
    for album in FEATURED {
        names.push(album.artist);
        used.insert(names.folded(names.len() - 1).into());
        tongues.push(album.tongue);
    }
    while names.len() < ARTISTS {
        // One in eight sings in another script: enough to meet them on every other screen.
        let tongue = if rng.below(8) == 0 { rng.pick(&OTHERS) } else { Tongue::English };
        if push_unused(&mut names, &mut used, |out| titles::artist(tongue, rng, out)) {
            tongues.push(tongue);
        }
    }
    names.shrink();
    (names, tongues)
}

/// The artist of each album. Everybody has at least one; a few have many.
fn deal_albums(artists: &Texts, rng: &mut Rng) -> Vec<u16> {
    let featured = FEATURED.len();
    let mut rest: Vec<u16> = (featured..artists.len()).map(|a| a as u16).collect();
    while rest.len() < ALBUMS - featured {
        // The power favours low numbers, so the featured artists get more albums.
        rest.push((rng.unit().powf(1.5) * artists.len() as f32) as u16);
    }
    rng.shuffle(&mut rest);
    let mut owners: Vec<u16> = (0..featured as u16).collect();
    owners.append(&mut rest);
    owners
}

/// Songs per album, with a sum of exactly `SONGS`.
fn song_counts(rng: &mut Rng) -> Vec<u16> {
    let mut counts: Vec<u16> = FEATURED.iter().map(|f| f.songs).collect();
    while counts.len() < ALBUMS {
        counts.push(match rng.below(100) {
            0..6 => 1,
            6..18 => rng.between(3, 6),
            18..88 => rng.between(8, 15),
            88..98 => rng.between(16, 24),
            _ => rng.between(25, 60),
        } as u16);
    }
    let mut sum: usize = counts.iter().map(|c| usize::from(*c)).sum();
    while sum != SONGS {
        let count = &mut counts[rng.between(FEATURED.len(), ALBUMS - 1)];
        if sum < SONGS {
            *count += 1;
            sum += 1;
        } else if *count > 7 {
            *count -= 1;
            sum -= 1;
        }
    }
    counts
}

fn song_length(rng: &mut Rng, songs_in_album: u16) -> u16 {
    if songs_in_album == 1 && rng.percent(30) {
        return rng.between(20 * 60, 78 * 60) as u16;
    }
    match rng.below(100) {
        0..5 => rng.between(38, 110) as u16,
        5..93 => (rng.between(110, 270) + rng.below(70)) as u16,
        _ => rng.between(340, 760) as u16,
    }
}

/// Oldest album first.
fn group_by_artist(albums: &[AlbumRow]) -> (Vec<AlbumId>, Vec<u32>) {
    let mut ids: Vec<u32> = (0..albums.len() as u32).collect();
    let key = |id: &u32| (albums[*id as usize].artist, albums[*id as usize].year, *id);
    ids.sort_unstable_by_key(key);
    let ends = (0..ARTISTS as u16)
        .map(|artist| ids.partition_point(|id| albums[*id as usize].artist <= artist) as u32)
        .collect();
    (ids.into_iter().map(AlbumId).collect(), ends)
}
