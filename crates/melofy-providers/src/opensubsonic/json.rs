//! The parts of the server's answers that are used. Unknown fields are ignored, as the
//! specification asks; known fields with a wrong type make the whole answer invalid.

use serde::Deserialize;

#[derive(Deserialize)]
pub struct Envelope {
    #[serde(rename = "subsonic-response")]
    pub response: Response,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Response {
    pub status: Status,
    pub error: Option<Failure>,
    pub open_subsonic_extensions: Option<Vec<Extension>>,
    pub search_result3: Option<SearchResult>,
    pub album_list2: Option<AlbumList>,
    pub album: Option<Album>,
    pub song: Option<Song>,
    pub lyrics_list: Option<LyricsList>,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Ok,
    Failed,
}

/// The message is not read, because it is free text from outside.
#[derive(Deserialize)]
pub struct Failure {
    pub code: i32,
}

/// An addition to the protocol that the server supports.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Extension {
    pub name: String,
    pub versions: Vec<u32>,
}

#[derive(Deserialize)]
pub struct SearchResult {
    #[serde(default)]
    pub album: Vec<Album>,
    #[serde(default)]
    pub song: Vec<Song>,
}

#[derive(Deserialize)]
pub struct AlbumList {
    #[serde(default)]
    pub album: Vec<Album>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Album {
    pub id: String,
    pub name: String,
    pub artist: Option<String>,
    pub cover_art: Option<String>,
    /// Seconds.
    pub duration: Option<u32>,
    /// Only in the answer to `getAlbum`.
    #[serde(default)]
    pub song: Vec<Song>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Song {
    pub id: String,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub track: Option<u32>,
    pub cover_art: Option<String>,
    /// Bytes.
    pub size: Option<u64>,
    /// File extension of the original.
    pub suffix: Option<String>,
    /// Seconds.
    pub duration: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsList {
    #[serde(default)]
    pub structured_lyrics: Vec<StructuredLyrics>,
}

#[derive(Deserialize)]
pub struct StructuredLyrics {
    pub synced: bool,
    /// Milliseconds; a positive value means that the lines appear earlier.
    #[serde(default)]
    pub offset: i64,
    #[serde(default)]
    pub line: Vec<Line>,
}

#[derive(Deserialize)]
pub struct Line {
    /// Milliseconds.
    pub start: Option<i64>,
    pub value: String,
}
