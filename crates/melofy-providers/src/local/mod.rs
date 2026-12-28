//! Music in one folder on this computer. Nothing outside that folder is ever read, and nothing
//! inside it is changed.

mod path;

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use melofy_provider_api::{
    Artwork, Capabilities, Capability, Container, Health, ImageFormat, Item, ItemId, ItemKind, Lyrics, MediaHandle,
    MediaLocation, Page, Provider, ProviderError, ProviderInfo,
};

use melofy_content::tags;
use melofy_content::text::decode;
use path::{MAX_DEPTH, is_link, is_placeholder, is_plain_name, reason, resolve};

/// Entries that are looked at in one folder. More than a person sorts into one place.
const MAX_ENTRIES: usize = 10_000;
/// Tags are read for each track of a page, so a page has to stay small.
const MAX_PAGE: usize = 500;
/// Limits for one search, which walks through the folder.
const MAX_SEARCHED: usize = 50_000;
const MAX_SEARCH_TIME: Duration = Duration::from_secs(3);
/// The longest songs with times for every word stay far below this.
const MAX_LYRICS: u64 = 512 * 1024;
const MAX_COVER: u64 = 10 * 1024 * 1024;

const COVER_NAMES: [&str; 3] = ["cover", "folder", "front"];
const COVER_EXTENSIONS: [&str; 4] = ["jpg", "jpeg", "png", "webp"];

pub struct LocalFolder {
    info: ProviderInfo,
    folder: PathBuf,
}

struct Entry {
    id: String,
    path: PathBuf,
    is_folder: bool,
    placeholder: bool,
}

impl LocalFolder {
    /// The folder may be missing at the moment, for example on an unplugged disk.
    pub fn new(id: impl Into<String>, name: impl Into<String>, folder: impl Into<PathBuf>) -> Self {
        let capabilities = Capabilities::NONE
            .with(Capability::Search)
            .with(Capability::Browse)
            .with(Capability::Artwork)
            .with(Capability::Lyrics);
        let info = ProviderInfo { id: id.into(), name: name.into(), capabilities };
        Self { info, folder: folder.into() }
    }

    fn root(&self) -> Result<PathBuf, ProviderError> {
        let root = self.folder.canonicalize().map_err(|_| ProviderError::Offline)?;
        if root.is_dir() { Ok(root) } else { Err(ProviderError::Offline) }
    }

    fn item(&self, id: &ItemId) -> Result<Item, ProviderError> {
        let (path, metadata) = resolve(&self.root()?, id.as_str())?;
        if metadata.is_file() && container(&path).is_none() {
            return Err(ProviderError::NotFound);
        }
        Ok(item(Entry {
            id: id.as_str().into(),
            path,
            is_folder: metadata.is_dir(),
            placeholder: is_placeholder(&metadata),
        }))
    }

    /// The path and size of an audio file.
    fn track(&self, id: &ItemId) -> Result<(PathBuf, Container, u64), ProviderError> {
        let (path, metadata) = resolve(&self.root()?, id.as_str())?;
        let container = container(&path).filter(|_| metadata.is_file());
        let container = container.ok_or(ProviderError::NotFound)?;
        if is_placeholder(&metadata) {
            return Err(ProviderError::Offline);
        }
        Ok((path, container, metadata.len()))
    }
}

impl Provider for LocalFolder {
    fn info(&self) -> &ProviderInfo {
        &self.info
    }

    fn health(&self) -> Health {
        if self.root().is_ok() { Health::Working } else { Health::Offline }
    }

    fn look_up(&self, ids: &[ItemId]) -> Vec<Result<Item, ProviderError>> {
        ids.iter().map(|id| self.item(id)).collect()
    }

    fn open(&self, id: &ItemId) -> Result<MediaHandle, ProviderError> {
        let (path, container, length) = self.track(id)?;
        Ok(MediaHandle {
            location: MediaLocation::File(path),
            container: Some(container),
            length: Some(length),
            seekable: true,
            gain: None,
        })
    }

    /// Prototype: compares names of files and folders only. Tags need the library's index.
    fn search(&self, text: &str, limit: usize) -> Result<Vec<Item>, ProviderError> {
        let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
        let limit = limit.min(MAX_PAGE);
        if words.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        let started = Instant::now();
        let mut searched = 0;
        let mut found = Vec::new();
        let mut folders = vec![(self.root()?, String::new())];
        while let Some((folder, id)) = folders.pop() {
            // A folder without access is no reason to hide the others.
            for entry in entries(&folder, &id).unwrap_or_default() {
                searched += 1;
                if searched > MAX_SEARCHED || started.elapsed() > MAX_SEARCH_TIME {
                    return Ok(found);
                }
                if entry.is_folder {
                    folders.push((entry.path, entry.id));
                } else if contains_all(&entry.id, &words) {
                    found.push(item(entry));
                    if found.len() == limit {
                        return Ok(found);
                    }
                }
            }
        }
        Ok(found)
    }

    fn list(&self, parent: Option<&ItemId>, offset: usize, limit: usize) -> Result<Page, ProviderError> {
        let root = self.root()?;
        let (folder, id) = match parent {
            None => (root, ""),
            Some(id) => {
                let (path, metadata) = resolve(&root, id.as_str())?;
                if !metadata.is_dir() {
                    return Err(ProviderError::NotFound);
                }
                (path, id.as_str())
            }
        };
        let entries = entries(&folder, id)?;
        let count = entries.len();
        let end = offset.saturating_add(limit.min(MAX_PAGE)).min(count);
        let items = entries.into_iter().take(end).skip(offset).map(item).collect();
        Ok(Page { items, next: (end > offset && end < count).then_some(end) })
    }

    /// The picture inside the song, else a picture file in the same folder.
    fn artwork(&self, id: &ItemId, _size: Option<u32>) -> Result<Artwork, ProviderError> {
        let root = self.root()?;
        let (_, metadata) = resolve(&root, id.as_str())?;
        let folder = if metadata.is_dir() {
            id.as_str()
        } else {
            let (path, ..) = self.track(id)?;
            if let Some(artwork) = tags::cover(&path).and_then(picture) {
                return Ok(artwork);
            }
            id.as_str().rsplit_once('/').map_or("", |(folder, _)| folder)
        };
        for name in COVER_NAMES {
            for extension in COVER_EXTENSIONS {
                let id = join(folder, &format!("{name}.{extension}"));
                let Ok(bytes) = small_file(&root, &id, MAX_COVER) else { continue };
                if let Some(artwork) = picture(bytes) {
                    return Ok(artwork);
                }
            }
        }
        Err(ProviderError::NotFound)
    }

    /// An `.lrc` file with the same name next to the song.
    fn lyrics(&self, id: &ItemId) -> Result<Lyrics, ProviderError> {
        self.track(id)?;
        let (stem, _) = id.as_str().rsplit_once('.').ok_or(ProviderError::NotFound)?;
        let bytes = small_file(&self.root()?, &format!("{stem}.lrc"), MAX_LYRICS)?;
        Ok(Lyrics::Lrc(decode(&bytes)))
    }
}

/// Folders first, then audio files, each by name. Links and everything else are left out.
fn entries(folder: &Path, id: &str) -> Result<Vec<Entry>, ProviderError> {
    let depth = if id.is_empty() { 0 } else { id.split('/').count() };
    let mut entries = Vec::new();
    for entry in fs::read_dir(folder).map_err(|e| reason(&e))?.take(MAX_ENTRIES).flatten() {
        let name = entry.file_name();
        let (Some(name), Ok(metadata)) = (name.to_str(), entry.metadata()) else { continue };
        if is_link(&metadata) || !is_plain_name(name) {
            continue;
        }
        let path = entry.path();
        let is_folder = metadata.is_dir();
        if (is_folder && depth < MAX_DEPTH) || (metadata.is_file() && container(&path).is_some()) {
            let placeholder = is_placeholder(&metadata);
            entries.push(Entry { id: join(id, name), path, is_folder, placeholder });
        }
    }
    entries.sort_by_cached_key(|e| (!e.is_folder, e.id.to_lowercase()));
    Ok(entries)
}

fn item(entry: Entry) -> Item {
    let name = entry.id.rsplit('/').next().unwrap_or_default();
    let id = ItemId::new(entry.id.as_str());
    if entry.is_folder {
        return Item {
            kind: ItemKind::Folder,
            title: name.into(),
            artist: None,
            album: None,
            track_number: None,
            duration: None,
            artwork: Some(id.clone()),
            explicit: false,
            id,
        };
    }
    let tags = if entry.placeholder { tags::Tags::default() } else { tags::read(&entry.path) };
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    Item {
        kind: ItemKind::Track,
        title: tags.title.unwrap_or_else(|| stem.into()),
        artist: tags.artist,
        album: tags.album,
        track_number: tags.track,
        duration: tags.duration,
        artwork: Some(id.clone()),
        explicit: false,
        id,
    }
}

fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() { name.into() } else { format!("{folder}/{name}") }
}

fn container(path: &Path) -> Option<Container> {
    Container::from_extension(path.extension()?.to_str()?)
}

fn contains_all(id: &str, words: &[String]) -> bool {
    let id = id.to_lowercase();
    words.iter().all(|word| id.contains(word))
}

fn small_file(root: &Path, id: &str, limit: u64) -> Result<Vec<u8>, ProviderError> {
    let (path, metadata) = resolve(root, id)?;
    if !metadata.is_file() || metadata.len() > limit || is_placeholder(&metadata) {
        return Err(ProviderError::NotFound);
    }
    let mut bytes = Vec::new();
    // The limit is applied again, because the file may have grown since.
    let file = File::open(path).map_err(|e| reason(&e))?;
    file.take(limit).read_to_end(&mut bytes).map_err(|e| reason(&e))?;
    Ok(bytes)
}

fn picture(bytes: Vec<u8>) -> Option<Artwork> {
    Some(Artwork { format: ImageFormat::detect(&bytes)?, bytes })
}
