//! YouTube Music without an account: search, home page, artists, albums, playlists, song radio, and
//! the audio of the songs. See `docs/STREAMING.md`.

pub mod account;
mod api;
mod play;
mod read;

use std::collections::VecDeque;
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use melofy_net::{Address, HttpClient};
use melofy_provider_api::{
    Artwork, Capabilities, Capability, Health, HttpAddress, HttpMedia, ImageFormat, Item, ItemId, ItemKind,
    MediaHandle, MediaLocation, Page, Provider, ProviderError, ProviderInfo, Renew,
};
use serde_json::{Value, json};
use url::Url;

use crate::reason::reason;
use api::{Api, More};

const HOME: &str = "FEmusic_home";
/// Pages with shelves of their own beside the front page: new music, and what is heard most.
const MORE_PAGES: [&str; 2] = ["FEmusic_explore", "FEmusic_charts"];
const MAX_COVER: usize = 10 * 1024 * 1024;
/// YouTube's own limit for a playlist.
const MAX_ITEMS: usize = 5_000;
/// Pages remembered for going back and for scrolling on.
const REMEMBERED: usize = 64;
/// The home page changes during the day; an open list should not change under the user.
const FRESH: Duration = Duration::from_secs(10 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Filter {
    /// The best of everything, as on the first page of results.
    All,
    Songs,
    Albums,
    Artists,
    Playlists,
}

/// Both with the most likely first.
#[derive(Clone, Debug, Default)]
pub struct Suggestions {
    /// Completed searches.
    pub words: Vec<String>,
    /// Artists, songs and others that fit at once.
    pub items: Vec<Item>,
}

pub struct YouTubeMusic {
    info: ProviderInfo,
    api: Arc<Api>,
    rest: Arc<play::Rest>,
    lists: Mutex<VecDeque<List>>,
}

/// As much of a list as was needed until now.
#[derive(Clone)]
struct List {
    id: String,
    items: Vec<Item>,
    more: Option<More>,
    read: Instant,
}

impl YouTubeMusic {
    /// Does not connect.
    pub fn new(client: HttpClient) -> Self {
        Self::at(client, api::SERVICE, play::PLAYER)
    }

    /// For tests, with a server of their own.
    pub fn at(client: HttpClient, service: &str, player: &str) -> Self {
        let capabilities =
            Capabilities::NONE.with(Capability::Search).with(Capability::Browse).with(Capability::Artwork);
        Self {
            info: ProviderInfo { id: "youtube".into(), name: "YouTube Music".into(), capabilities },
            api: Arc::new(Api::new(client, service, player)),
            rest: Arc::default(),
            lists: Mutex::default(),
        }
    }

    pub fn find(&self, text: &str, filter: Filter, limit: usize) -> Result<Vec<Item>, ProviderError> {
        if text.trim().is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        let mut document = json!({ "query": text });
        // Names of the buttons above the results, as the web page sends them.
        let (kind, button) = match filter {
            Filter::All => (None, None),
            Filter::Songs => (Some(ItemKind::Track), Some("EgWKAQIIAWoKEAkQBRAKEAMQBA==")),
            Filter::Albums => (Some(ItemKind::Album), Some("EgWKAQIYAWoKEAkQChAFEAMQBA==")),
            Filter::Artists => (Some(ItemKind::Artist), Some("EgWKAQIgAWoKEAkQChAFEAMQBA==")),
            Filter::Playlists => (Some(ItemKind::Playlist), Some("EgeKAQQoAEABagwQDhAKEAMQBBAJEAU=")),
        };
        if let Some(button) = button {
            document["params"] = button.into();
        }
        let mut found = read::items(&self.api.call("search", document)?);
        found.retain(|item| kind.is_none_or(|kind| item.kind == kind));
        found.truncate(limit);
        Ok(found)
    }

    /// What people search for with this beginning, and what they mostly mean by it.
    pub fn suggest(&self, text: &str) -> Result<Suggestions, ProviderError> {
        if text.trim().is_empty() {
            return Ok(Suggestions::default());
        }
        let answer = self.api.call("music/get_search_suggestions", json!({ "input": text }))?;
        Ok(Suggestions { words: read::suggestions(&answer), items: read::items(&answer) })
    }

    /// The text that YouTube Music shows for a song, without times, and who wrote it down.
    pub fn lyrics(&self, song: &ItemId) -> Result<Option<(String, String)>, ProviderError> {
        let ("song", video) = part(song.as_str())? else { return Err(ProviderError::NotFound) };
        let about = self.api.call("next", json!({ "videoId": video }))?;
        let Some(page) = read::lyrics_page(&about).filter(|page| is_plain(page)) else { return Ok(None) };
        Ok(read::lyrics(&self.browse(page)?))
    }

    /// Leaves YouTube's player alone for ten minutes, for when a file server has kept something back.
    pub fn pause(&self) {
        self.rest.begin();
    }

    /// An endless mix that begins with this song. Hand the result to [`Provider::list`].
    pub fn radio(song: &ItemId) -> Option<ItemId> {
        Some(ItemId::new(format!("radio:{}", song.as_str().strip_prefix("song:")?)))
    }

    /// The pages that belong to the front page: visitors without an account find little on that one.
    pub fn front_pages() -> impl Iterator<Item = ItemId> {
        MORE_PAGES.iter().map(|page| ItemId::new(format!("page:{page}")))
    }

    fn browse(&self, page: &str) -> Result<Value, ProviderError> {
        self.api.call("browse", json!({ "browseId": page }))
    }

    fn remembered(&self, id: &str) -> Option<List> {
        let lists = self.lists.lock().unwrap_or_else(PoisonError::into_inner);
        lists.iter().find(|list| list.id == id && list.read.elapsed() < FRESH).cloned()
    }

    fn remember(&self, list: List) {
        let mut lists = self.lists.lock().unwrap_or_else(PoisonError::into_inner);
        lists.retain(|old| old.id != list.id);
        lists.push_back(list);
        while lists.len() > REMEMBERED {
            lists.pop_front();
        }
    }

    fn begin(&self, id: &str) -> Result<List, ProviderError> {
        let (kind, page) = part(id)?;
        let list = |items, more| List { id: id.to_owned(), items, more, read: Instant::now() };
        match kind {
            "home" => {
                let answer = self.browse(HOME)?;
                Ok(list(self.shelves(HOME, 0, &answer), read::more(&answer)))
            }
            "artist" | "page" => Ok(list(self.shelves(page, 0, &self.browse(page)?), None)),
            "album" => {
                let answer = self.browse(page)?;
                let about = read::header(&answer, &ItemId::new(id), ItemKind::Album);
                let mut items = read::tracks(&answer);
                // The rows leave out what the top of the page has already said.
                if let Some(about) = about {
                    for item in &mut items {
                        item.album = Some(about.title.clone());
                        item.artist = item.artist.take().or_else(|| about.artist.clone());
                        item.artwork = item.artwork.take().or_else(|| about.artwork.clone());
                    }
                }
                Ok(list(items, None))
            }
            "playlist" => {
                let answer = self.browse(page)?;
                Ok(list(numberless(read::tracks(&answer)), read::more(&answer)))
            }
            "radio" => {
                let document = json!({ "videoId": page, "playlistId": format!("RDAMVM{page}"), "isAudioOnly": true });
                Ok(list(read::tracks(&self.api.call("next", document)?), None))
            }
            // Forgotten in the meantime: reading its page again brings it back.
            "shelf" => {
                let (page, _) = page.rsplit_once('/').ok_or(ProviderError::NotFound)?;
                self.shelves(page, 0, &self.browse(page)?);
                self.remembered(id).ok_or(ProviderError::NotFound)
            }
            _ => Err(ProviderError::NotFound),
        }
    }

    /// Remembers the contents of each shelf and returns the shelves as folders.
    fn shelves(&self, page: &str, first: usize, answer: &Value) -> Vec<Item> {
        let folder = |(number, shelf): (usize, read::Shelf)| {
            let id = format!("shelf:{page}/{number}");
            let artwork = shelf.items[0].artwork.clone();
            self.remember(List { id: id.clone(), items: shelf.items, more: None, read: Instant::now() });
            Item {
                id: ItemId::new(id),
                kind: ItemKind::Folder,
                title: shelf.title,
                artist: None,
                album: None,
                track_number: None,
                duration: None,
                artwork,
                explicit: false,
            }
        };
        read::shelves(answer).into_iter().enumerate().map(|(n, shelf)| folder((first + n, shelf))).collect()
    }

    fn extend(&self, list: &mut List, more: &More) -> Result<(), ProviderError> {
        let answer = self.api.more("browse", more)?;
        let before = list.items.len();
        list.items.extend(match list.id.as_str() {
            "home:" => self.shelves(HOME, before, &answer),
            _ => numberless(read::tracks(&answer)),
        });
        // Nothing new means the end, whatever the answer says; otherwise this could go on forever.
        list.more = read::more(&answer).filter(|next| list.items.len() > before && next != more);
        Ok(())
    }

    fn item(&self, id: &ItemId) -> Result<Item, ProviderError> {
        let (kind, page) = part(id.as_str())?;
        let kind = match kind {
            "song" => {
                let answer = self.api.call("next", json!({ "videoId": page }))?;
                return read::tracks(&answer).into_iter().find(|item| item.id == *id).ok_or(ProviderError::NotFound);
            }
            "album" => ItemKind::Album,
            "artist" => ItemKind::Artist,
            "playlist" => ItemKind::Playlist,
            _ => return Err(ProviderError::NotFound),
        };
        read::header(&self.browse(page)?, id, kind).ok_or(ProviderError::NotFound)
    }
}

impl fmt::Debug for YouTubeMusic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("YouTubeMusic")
    }
}

impl Provider for YouTubeMusic {
    fn info(&self) -> &ProviderInfo {
        &self.info
    }

    fn health(&self) -> Health {
        match self.browse(HOME) {
            Ok(_) => Health::Working,
            Err(ProviderError::Offline) => Health::Offline,
            Err(_) => Health::Limited,
        }
    }

    fn look_up(&self, ids: &[ItemId]) -> Vec<Result<Item, ProviderError>> {
        ids.iter().map(|id| self.item(id)).collect()
    }

    fn open(&self, id: &ItemId) -> Result<MediaHandle, ProviderError> {
        let ("song", video) = part(id.as_str())? else { return Err(ProviderError::NotFound) };
        let audio = play::audio(&self.api, &self.rest, video, None)?;
        let (api, rest, video, format) = (self.api.clone(), self.rest.clone(), video.to_owned(), audio.format);
        // The same file again; another one would go on in the wrong place.
        let renew: Renew = Arc::new(move || Ok(address(play::audio(&api, &rest, &video, Some(format))?.address)));
        Ok(MediaHandle {
            location: MediaLocation::Http(HttpMedia { address: address(audio.address), renew: Some(renew) }),
            container: Some(audio.container),
            length: audio.length,
            seekable: true,
            gain: audio.gain,
        })
    }

    fn search(&self, text: &str, limit: usize) -> Result<Vec<Item>, ProviderError> {
        self.find(text, Filter::All, limit)
    }

    /// The top level is the home page. Its shelves and those of an artist are folders.
    fn list(&self, parent: Option<&ItemId>, offset: usize, limit: usize) -> Result<Page, ProviderError> {
        let id = parent.map_or("home:", ItemId::as_str);
        let mut list = match self.remembered(id) {
            Some(list) => list,
            None => self.begin(id)?,
        };
        let end = offset.saturating_add(limit);
        while list.items.len() < end.min(MAX_ITEMS)
            && let Some(more) = list.more.take()
        {
            if let Err(error) = self.extend(&mut list, &more) {
                // What is there can be shown; the next request tries again.
                list.more = Some(more);
                if list.items.len() <= offset {
                    return Err(error);
                }
                break;
            }
        }
        let next = (end < list.items.len() || list.more.is_some()).then(|| end.min(list.items.len()));
        let page = Page { items: list.items.iter().skip(offset).take(limit).cloned().collect(), next };
        self.remember(list);
        Ok(page)
    }

    fn artwork(&self, id: &ItemId, size: Option<u32>) -> Result<Artwork, ProviderError> {
        let address = id.as_str().strip_prefix("cover:").ok_or(ProviderError::NotFound)?;
        let address = picture_address(address, size).ok_or(ProviderError::NotPermitted)?;
        // Pictures of videos come in fixed sizes, and not every video has the large one.
        let large = address.strip_suffix("/mqdefault.jpg").filter(|_| size.is_some_and(|size| size > 180));
        let large = large
            .and_then(|video| self.api.client.get(&Address::new(format!("{video}/maxresdefault.jpg")), MAX_COVER).ok());
        let answer = large.map_or_else(|| self.api.client.get(&Address::new(address), MAX_COVER), Ok);
        let bytes = answer.map_err(reason)?.bytes;
        let format = ImageFormat::detect(&bytes).ok_or(ProviderError::Unsupported)?;
        Ok(Artwork { format, bytes })
    }
}

fn address(from: Address) -> HttpAddress {
    HttpAddress { url: from.url, headers: from.headers, expires: from.expires }
}

/// `home:` alone has nothing after the colon.
fn part(id: &str) -> Result<(&str, &str), ProviderError> {
    let (kind, page) = id.split_once(':').ok_or(ProviderError::NotFound)?;
    let known = match kind {
        "home" => page.is_empty(),
        "shelf" => page.rsplit_once('/').is_some_and(|(page, number)| is_plain(page) && is_plain(number)),
        _ => is_plain(page),
    };
    known.then_some((kind, page)).ok_or(ProviderError::NotFound)
}

/// The characters that YouTube uses in names of songs and pages.
fn is_plain(id: &str) -> bool {
    (1..=256).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Playlists count nothing worth showing.
fn numberless(mut items: Vec<Item>) -> Vec<Item> {
    items.iter_mut().for_each(|item| item.track_number = None);
    items
}

/// Pictures come from Google's picture servers only. Those make any size, named at the end.
fn picture_address(address: &str, size: Option<u32>) -> Option<String> {
    let url = Url::parse(address).ok().filter(|url| url.scheme() == "https")?;
    let host = url.host_str()?;
    if !["googleusercontent.com", "ggpht.com", "ytimg.com"]
        .iter()
        .any(|known| host.strip_suffix(known).is_some_and(|rest| rest.ends_with('.')))
    {
        return None;
    }
    Some(match (size, address.rsplit_once("=w")) {
        (Some(size), Some((picture, _))) => {
            let size = size.clamp(16, 2048);
            format!("{picture}=w{size}-h{size}-l90-rj")
        }
        _ => address.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_only_from_google() {
        let of = |address| picture_address(address, Some(300));
        let sized = "https://yt3.googleusercontent.com/abc=w300-h300-l90-rj";
        assert_eq!(of("https://yt3.googleusercontent.com/abc=w60-h60-l90-rj").as_deref(), Some(sized));
        assert!(of("https://i.ytimg.com/vi/abc/hq720.jpg").is_some());
        for bad in
            ["http://i.ytimg.com/a", "https://evilytimg.com/a", "https://ytimg.com.example/a", "file:///c:/a", ""]
        {
            assert_eq!(of(bad), None, "{bad}");
        }
    }

    #[test]
    fn names_of_pages() {
        for good in ["home:", "song:J7p4bzqLvCw", "shelf:FEmusic_home/3", "album:MPREb_a-b"] {
            assert!(part(good).is_ok(), "{good}");
        }
        for bad in ["", "home", "song:", "song:a b", "song:a&b=c", "shelf:x", "album:../x"] {
            assert!(part(bad).is_err(), "{bad}");
        }
    }
}
