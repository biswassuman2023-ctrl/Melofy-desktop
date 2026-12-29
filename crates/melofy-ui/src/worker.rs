//! Threads for everything that takes longer than a frame: covers, lyrics and filtered lists.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use melofy_api::{AlbumId, ArtistId, Library, Lyrics, PlaylistId, Problem, SongId, Sort};
use slint::{Rgb8Pixel, SharedPixelBuffer};

use crate::art::{self, Art, Picture};
use crate::backdrop;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoverUse {
    /// The full player and the mini player.
    Large,
    /// An album opened in place.
    Panel,
    /// The head of a page.
    Page,
}

pub enum Job {
    /// The small cover of the song that plays, and the background made from it.
    Song {
        album: AlbumId,
        side: u32,
        light: bool,
        /// False where a theme gives the background.
        backdrop: bool,
    },
    Cover {
        art: Art,
        side: u32,
        use_for: CoverUse,
    },
    /// The cover as a file for the media controls of Windows.
    Card(AlbumId),
    Lyrics(SongId),
    List {
        serial: u64,
        kind: ListKind,
        filter: String,
        sort: Sort,
    },
    /// Everything with this name, for the search.
    Find {
        serial: u64,
        query: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListKind {
    Albums,
    Songs,
    Artists,
    Playlists,
}

/// Identifiers of one list in the order of display.
#[derive(Clone, Debug)]
pub enum Ids {
    Albums(Arc<[AlbumId]>),
    Songs(Arc<[SongId]>),
    Artists(Arc<[ArtistId]>),
    Playlists(Arc<[PlaylistId]>),
}

impl Ids {
    pub fn kind(&self) -> ListKind {
        match self {
            Ids::Albums(_) => ListKind::Albums,
            Ids::Songs(_) => ListKind::Songs,
            Ids::Artists(_) => ListKind::Artists,
            Ids::Playlists(_) => ListKind::Playlists,
        }
    }

    pub fn len(&self) -> usize {
        match self {
            Ids::Albums(ids) => ids.len(),
            Ids::Songs(ids) => ids.len(),
            Ids::Artists(ids) => ids.len(),
            Ids::Playlists(ids) => ids.len(),
        }
    }

    /// Where the entry at `index` stands in `other`.
    pub fn find_in(&self, index: usize, other: &Ids) -> Option<usize> {
        fn find<T: PartialEq>(from: &[T], index: usize, to: &[T]) -> Option<usize> {
            let wanted = from.get(index)?;
            // Mostly it has not moved far; the same place is the best guess.
            if to.get(index) == Some(wanted) { Some(index) } else { to.iter().position(|id| id == wanted) }
        }
        match (self, other) {
            (Ids::Albums(a), Ids::Albums(b)) => find(a, index, b),
            (Ids::Songs(a), Ids::Songs(b)) => find(a, index, b),
            (Ids::Artists(a), Ids::Artists(b)) => find(a, index, b),
            (Ids::Playlists(a), Ids::Playlists(b)) => find(a, index, b),
            _ => None,
        }
    }
}

/// What a search found. Names that begin with the query come first, then those with a word that does.
#[derive(Clone, Debug, Default)]
pub struct Found {
    pub albums: Arc<[AlbumId]>,
    pub songs: Arc<[SongId]>,
    pub artists: Arc<[ArtistId]>,
    pub playlists: Arc<[PlaylistId]>,
}

pub enum Done {
    Song {
        album: AlbumId,
        small: Option<Picture>,
        backdrop: Option<SharedPixelBuffer<Rgb8Pixel>>,
    },
    Cover {
        art: Art,
        use_for: CoverUse,
        picture: Option<Picture>,
    },
    Card(AlbumId, Vec<u8>),
    /// `Err` if nobody could be asked.
    Lyrics(SongId, Result<Option<Arc<Lyrics>>, Problem>),
    List {
        serial: u64,
        ids: Ids,
    },
    Found {
        serial: u64,
        query: String,
        found: Found,
    },
}

pub fn list(library: &dyn Library, kind: ListKind, filter: &str, sort: Sort) -> Ids {
    match kind {
        ListKind::Albums => Ids::Albums(library.albums(filter, sort)),
        ListKind::Songs => Ids::Songs(library.songs(filter, sort)),
        ListKind::Artists => Ids::Artists(library.artists(filter)),
        ListKind::Playlists => Ids::Playlists(library.playlists(filter)),
    }
}

/// Covers and lyrics have threads of their own: online ones may take their time, and the search must
/// not wait.
pub struct Workers {
    covers: Sender<Job>,
    lyrics: Sender<Job>,
    others: Sender<Job>,
}

impl Workers {
    /// The threads end together with this object.
    pub fn start(library: &Arc<dyn Library>, deliver: impl Fn(Done) + Send + Clone + 'static) -> std::io::Result<Self> {
        let thread = |name: &str| {
            let (sender, jobs) = channel();
            let (library, deliver) = (library.clone(), deliver.clone());
            std::thread::Builder::new().name(name.into()).spawn(move || work(&*library, &jobs, &deliver))?;
            std::io::Result::Ok(sender)
        };
        Ok(Self {
            covers: thread("melofy-ui-covers")?,
            lyrics: thread("melofy-ui-lyrics")?,
            others: thread("melofy-ui-work")?,
        })
    }

    pub fn send(&self, job: Job) {
        let to = match job {
            Job::Song { .. } | Job::Cover { .. } | Job::Card(_) => &self.covers,
            Job::Lyrics(_) => &self.lyrics,
            Job::Find { .. } | Job::List { .. } => &self.others,
        };
        // Fails only if the thread is gone, and then nobody waits for the answer.
        let _ = to.send(job);
    }
}

fn work(library: &dyn Library, jobs: &Receiver<Job>, deliver: &dyn Fn(Done)) {
    while let Ok(first) = jobs.recv() {
        let mut waiting = vec![first];
        waiting.extend(jobs.try_iter());
        // Fast typing and fast skipping leave requests nobody waits for any more.
        for index in 0..waiting.len() {
            if !waiting[index + 1..].iter().any(|later| replaces(later, &waiting[index])) {
                deliver(run(library, &waiting[index]));
            }
        }
    }
}

fn replaces(later: &Job, earlier: &Job) -> bool {
    match (later, earlier) {
        (Job::Cover { use_for: a, .. }, Job::Cover { use_for: b, .. }) => a == b,
        (Job::Song { .. }, Job::Song { .. })
        | (Job::Card(_), Job::Card(_))
        | (Job::Lyrics(_), Job::Lyrics(_))
        | (Job::List { .. }, Job::List { .. })
        | (Job::Find { .. }, Job::Find { .. }) => true,
        _ => false,
    }
}

fn find(library: &dyn Library, query: &str) -> Found {
    let sort = Sort::RecentlyAdded;
    Found {
        albums: ranked(&library.albums(query, sort), query, |id| library.album(id).map(|album| album.title)),
        songs: ranked(&library.songs(query, sort), query, |id| library.song(id).map(|song| song.title)),
        artists: ranked(&library.artists(query), query, |id| library.artist(id).map(|artist| artist.name)),
        playlists: ranked(&library.playlists(query), query, |id| library.playlist(id).map(|list| list.title)),
    }
}

/// Looks at the first thousand only: a single letter finds half of a large library.
fn ranked<T: Copy>(ids: &[T], query: &str, name: impl Fn(T) -> Option<Arc<str>>) -> Arc<[T]> {
    const LOOK: usize = 1000;
    let query = query.to_lowercase();
    let rank = |id: &T| {
        let name = name(*id).map(|name| name.to_lowercase()).unwrap_or_default();
        let word = || name.split(|c: char| !c.is_alphanumeric()).any(|word| word.starts_with(&query));
        if name.starts_with(&query) { 0 } else { 2 - u8::from(word()) }
    };
    let (looked, rest) = ids.split_at(ids.len().min(LOOK));
    let mut looked = looked.to_vec();
    looked.sort_by_cached_key(rank);
    looked.extend_from_slice(rest);
    looked.into()
}

fn run(library: &dyn Library, job: &Job) -> Done {
    match job {
        Job::Song { album, side, light, backdrop } => {
            let mut small = library.cover(*album, *side).as_ref().and_then(art::square);
            let backdrop = backdrop.then(|| backdrop::draw(small.as_ref(), None, *light));
            if let Some(small) = &mut small {
                art::round(small, art::ROUND_THUMB);
            }
            Done::Song { album: *album, small, backdrop }
        }
        Job::Cover { art, side, use_for } => {
            let rounding = if *use_for == CoverUse::Page { art::ROUND_TILE } else { art::ROUND_LARGE };
            Done::Cover { art: *art, use_for: *use_for, picture: art::load(library, *art, *side, rounding) }
        }
        Job::Card(album) => {
            let cover = library.cover(*album, crate::desk::CARD);
            Done::Card(*album, cover.as_ref().map(crate::desk::bitmap).unwrap_or_default())
        }
        Job::Lyrics(song) => {
            let lyrics = library.lyrics(*song).filter(|lyrics| !lyrics.lines.is_empty());
            let problem = || library.online().and_then(|online| online.lyrics_problem(*song));
            Done::Lyrics(
                *song,
                match lyrics {
                    Some(lyrics) => Ok(Some(Arc::new(crate::timeline::prepare(&lyrics)))),
                    None => problem().map_or(Ok(None), Err),
                },
            )
        }
        Job::Find { serial, query } => {
            Done::Found { serial: *serial, query: query.clone(), found: find(library, query) }
        }
        Job::List { serial, kind, filter, sort } => {
            Done::List { serial: *serial, ids: list(library, *kind, filter, *sort) }
        }
    }
}
