//! Servers that speak OpenSubsonic, following <https://opensubsonic.netlify.app>.

mod api;
mod json;

use std::fmt;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use melofy_net::HttpClient;
use melofy_provider_api::{
    Artwork, Capabilities, Capability, Container, Health, HttpAddress, HttpMedia, ImageFormat,
    Item, ItemId, ItemKind, LyricLine, Lyrics, MediaHandle, MediaLocation, Page, Provider,
    ProviderError, ProviderInfo, Renew,
};

pub use api::{Auth, Secret};
pub use json::Extension;

use melofy_content::text::clean;
use api::Api;

/// The most that the specification allows for lists of albums.
const MAX_PAGE: usize = 500;
const MAX_COVER: usize = 10 * 1024 * 1024;
/// More than the longest rap song.
const MAX_LINES: usize = 5_000;
const MAX_ID: usize = 512;

/// What the user entered for a server. The caller keeps the secret in safe storage; this crate
/// holds it in memory only.
#[derive(Clone, Debug)]
pub struct ServerConfig {
    pub id: String,
    pub name: String,
    /// For example `https://music.example`, with a path if the server has one.
    pub address: String,
    pub auth: Auth,
}

pub struct OpenSubsonic {
    info: ProviderInfo,
    api: Arc<Api>,
    extensions: OnceLock<Vec<Extension>>,
}

/// The server keeps separate lists of IDs, so ours say which list is meant.
#[derive(Clone, Copy)]
enum Id<'a> {
    Song(&'a str),
    Album(&'a str),
    Cover(&'a str),
}

impl OpenSubsonic {
    /// Does not connect. Fails only if the address is not a web address.
    pub fn new(client: HttpClient, config: ServerConfig) -> Result<Self, ProviderError> {
        let capabilities = Capabilities::NONE
            .with(Capability::Search)
            .with(Capability::Browse)
            .with(Capability::Artwork)
            .with(Capability::Lyrics);
        Ok(Self {
            info: ProviderInfo { id: config.id, name: config.name, capabilities },
            api: Arc::new(Api::new(client, &config.address, config.auth)?),
            extensions: OnceLock::new(),
        })
    }

    /// Additions to the protocol that the server supports, asked once.
    pub fn extensions(&self) -> Result<&[Extension], ProviderError> {
        if let Some(known) = self.extensions.get() {
            return Ok(known);
        }
        let answer = self.api.call_public("getOpenSubsonicExtensions")?;
        let list = answer.open_subsonic_extensions.ok_or(ProviderError::Unsupported)?;
        Ok(self.extensions.get_or_init(|| list))
    }

    fn song(&self, id: &str) -> Result<json::Song, ProviderError> {
        self.api.call("getSong", &[("id", id)])?.song.ok_or(ProviderError::Unsupported)
    }

    fn album(&self, id: &str) -> Result<json::Album, ProviderError> {
        self.api.call("getAlbum", &[("id", id)])?.album.ok_or(ProviderError::Unsupported)
    }

    fn item(&self, id: &ItemId) -> Result<Item, ProviderError> {
        match Id::parse(id)? {
            Id::Song(id) => self.song(id).map(song_item),
            Id::Album(id) => self.album(id).map(album_item),
            Id::Cover(_) => Err(ProviderError::NotFound),
        }
    }
}

impl fmt::Debug for OpenSubsonic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "OpenSubsonic({})", self.info.id)
    }
}

impl Provider for OpenSubsonic {
    fn info(&self) -> &ProviderInfo {
        &self.info
    }

    fn health(&self) -> Health {
        match self.api.call("ping", &[]) {
            Ok(_) => Health::Working,
            Err(ProviderError::NeedsSignIn) => Health::NeedsSignIn,
            Err(ProviderError::Offline) => Health::Offline,
            Err(_) => Health::Limited,
        }
    }

    fn look_up(&self, ids: &[ItemId]) -> Vec<Result<Item, ProviderError>> {
        ids.iter().map(|id| self.item(id)).collect()
    }

    /// Asks for the song first. That costs a request, but gives the format, and a refusal arrives
    /// here with its reason instead of later in the middle of reading.
    fn open(&self, id: &ItemId) -> Result<MediaHandle, ProviderError> {
        let Id::Song(id) = Id::parse(id)? else { return Err(ProviderError::NotFound) };
        let song = self.song(id)?;
        let api = self.api.clone();
        let id = id.to_owned();
        // `raw` asks for the original file, which has a fixed length and can be read in ranges.
        let renew: Renew = Arc::new(move || {
            let address = api.address("stream", &[("id", &id), ("format", "raw")])?;
            Ok(HttpAddress {
                url: address.url,
                headers: address.headers,
                expires: address.expires,
            })
        });
        Ok(MediaHandle {
            location: MediaLocation::Http(HttpMedia { address: renew()?, renew: Some(renew) }),
            container: song.suffix.as_deref().and_then(Container::from_extension),
            length: song.size,
            seekable: true,
        })
    }

    /// Some albums first, then songs.
    fn search(&self, text: &str, limit: usize) -> Result<Vec<Item>, ProviderError> {
        let limit = limit.min(MAX_PAGE);
        let text = clean(text).unwrap_or_default();
        // An empty text means "everything" to the server.
        if text.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        let albums = limit / 4;
        let answer = self.api.call(
            "search3",
            &[
                ("query", &text),
                ("artistCount", "0"),
                ("albumCount", &albums.to_string()),
                ("songCount", &limit.to_string()),
            ],
        )?;
        let found = answer.search_result3.ok_or(ProviderError::Unsupported)?;
        let albums = found.album.into_iter().take(albums).map(album_item);
        Ok(albums.chain(found.song.into_iter().map(song_item)).take(limit).collect())
    }

    fn list(
        &self,
        parent: Option<&ItemId>,
        offset: usize,
        limit: usize,
    ) -> Result<Page, ProviderError> {
        let limit = limit.min(MAX_PAGE);
        let Some(parent) = parent else {
            let answer = self.api.call(
                "getAlbumList2",
                &[
                    ("type", "alphabeticalByName"),
                    ("size", &limit.to_string()),
                    ("offset", &offset.to_string()),
                ],
            )?;
            let albums = answer.album_list2.ok_or(ProviderError::Unsupported)?.album;
            let items: Vec<Item> = albums.into_iter().take(limit).map(album_item).collect();
            // The server does not tell the total, so a full page may be followed by an empty one.
            let next = (limit > 0 && items.len() == limit).then(|| offset.saturating_add(limit));
            return Ok(Page { items, next });
        };
        let Id::Album(id) = Id::parse(parent)? else { return Err(ProviderError::NotFound) };
        let songs = self.album(id)?.song;
        let count = songs.len();
        let end = offset.saturating_add(limit).min(count);
        let items = songs.into_iter().take(end).skip(offset).map(song_item).collect();
        Ok(Page { items, next: (end > offset && end < count).then_some(end) })
    }

    fn artwork(&self, id: &ItemId, size: Option<u32>) -> Result<Artwork, ProviderError> {
        let cover = match Id::parse(id)? {
            Id::Cover(id) => id.to_owned(),
            Id::Song(id) => self.song(id)?.cover_art.ok_or(ProviderError::NotFound)?,
            Id::Album(id) => self.album(id)?.cover_art.ok_or(ProviderError::NotFound)?,
        };
        let size = size.map(|size| size.to_string());
        let mut parameters = vec![("id", cover.as_str())];
        parameters.extend(size.as_deref().map(|size| ("size", size)));
        let bytes = self.api.binary("getCoverArt", &parameters, MAX_COVER)?;
        let format = ImageFormat::detect(&bytes).ok_or(ProviderError::Unsupported)?;
        Ok(Artwork { format, bytes })
    }

    /// Prototype: whole lines only. Version 2 of the extension also has times for words.
    fn lyrics(&self, id: &ItemId) -> Result<Lyrics, ProviderError> {
        let Id::Song(id) = Id::parse(id)? else { return Err(ProviderError::NotFound) };
        if !self.extensions()?.iter().any(|extension| extension.name == "songLyrics") {
            return Err(ProviderError::NotFound);
        }
        let answer = self.api.call("getLyricsBySongId", &[("id", id)])?;
        let mut found = answer.lyrics_list.ok_or(ProviderError::Unsupported)?.structured_lyrics;
        found.retain(|lyrics| !lyrics.line.is_empty());
        // Stable, so among equals the server's order decides.
        found.sort_by_key(|lyrics| !lyrics.synced);
        let lyrics = found.into_iter().next().ok_or(ProviderError::NotFound)?;
        let (synced, offset) = (lyrics.synced, lyrics.offset);
        let line = |line: json::Line| LyricLine {
            start: line.start.filter(|_| synced).map(|start| {
                let start = start.saturating_sub(offset);
                Duration::from_millis(u64::try_from(start).unwrap_or(0))
            }),
            // An empty line is a pause and has to stay.
            text: clean(&line.value).unwrap_or_default(),
        };
        Ok(Lyrics::Lines(lyrics.line.into_iter().take(MAX_LINES).map(line).collect()))
    }
}

impl<'a> Id<'a> {
    fn parse(id: &'a ItemId) -> Result<Self, ProviderError> {
        match id.as_str().split_once(':') {
            Some((_, id)) if id.is_empty() || id.len() > MAX_ID => Err(ProviderError::NotFound),
            Some(("song", id)) => Ok(Self::Song(id)),
            Some(("album", id)) => Ok(Self::Album(id)),
            Some(("cover", id)) => Ok(Self::Cover(id)),
            _ => Err(ProviderError::NotFound),
        }
    }
}

fn cover_id(cover: Option<String>) -> Option<ItemId> {
    cover.map(|id| ItemId::new(format!("cover:{id}")))
}

fn seconds(duration: Option<u32>) -> Option<Duration> {
    duration.filter(|d| *d > 0).map(|d| Duration::from_secs(d.into()))
}

fn song_item(song: json::Song) -> Item {
    Item {
        id: ItemId::new(format!("song:{}", song.id)),
        kind: ItemKind::Track,
        title: clean(&song.title).unwrap_or_default(),
        artist: song.artist.as_deref().and_then(clean),
        album: song.album.as_deref().and_then(clean),
        track_number: song.track,
        duration: seconds(song.duration),
        artwork: cover_id(song.cover_art),
    }
}

fn album_item(album: json::Album) -> Item {
    Item {
        id: ItemId::new(format!("album:{}", album.id)),
        kind: ItemKind::Album,
        title: clean(&album.name).unwrap_or_default(),
        artist: album.artist.as_deref().and_then(clean),
        album: None,
        track_number: None,
        duration: seconds(album.duration),
        artwork: cover_id(album.cover_art),
    }
}
