use std::fmt;
use std::time::Duration;

/// Names an item inside one provider. Only that provider may look inside; everybody else stores
/// it and hands it back.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ItemId(String);

impl ItemId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ItemKind {
    Folder,
    Artist,
    Album,
    Playlist,
    Track,
}

/// What is known about an item. All text comes from files or servers and is untrusted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub id: ItemId,
    pub kind: ItemKind,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub track_number: Option<u32>,
    pub duration: Option<Duration>,
    /// Hand this to [`crate::Provider::artwork`]. Present does not promise that there is a picture.
    pub artwork: Option<ItemId>,
    /// The source warns of explicit words.
    pub explicit: bool,
}

/// One page of a list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    pub items: Vec<Item>,
    /// Ask for this offset to continue. `None` at the end.
    pub next: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ImageFormat {
    Jpeg,
    Png,
    WebP,
}

impl ImageFormat {
    /// Looks at the first bytes. Declared types and file names are not reliable.
    pub fn detect(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            Some(Self::Jpeg)
        } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            Some(Self::Png)
        } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
            Some(Self::WebP)
        } else {
            None
        }
    }
}

/// An encoded picture.
#[derive(Clone, PartialEq, Eq)]
pub struct Artwork {
    pub format: ImageFormat,
    pub bytes: Vec<u8>,
}

impl fmt::Debug for Artwork {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Artwork({:?}, {} bytes)", self.format, self.bytes.len())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lyrics {
    /// The text of an `.lrc` file, not parsed.
    Lrc(String),
    /// Lines that the source has already separated.
    Lines(Vec<LyricLine>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LyricLine {
    /// From the start of the song. `None` if the lyrics have no times.
    pub start: Option<Duration>,
    pub text: String,
}
