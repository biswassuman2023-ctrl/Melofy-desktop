use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use crate::ProviderError;

/// How to read a song. A provider neither decodes nor downloads in its own way.
#[derive(Clone, Debug)]
pub struct MediaHandle {
    pub location: MediaLocation,
    pub container: Option<Container>,
    /// Bytes, as far as the provider knows. The transport trusts only what it sees itself.
    pub length: Option<u64>,
    pub seekable: bool,
    /// Decibels that bring the song to the loudness of the others (-14 LUFS), if the source knows.
    pub gain: Option<f32>,
}

#[derive(Clone)]
pub enum MediaLocation {
    File(PathBuf),
    Http(HttpMedia),
    /// Declared, so that adding radio later does not change the contract. No provider returns it.
    Live(LiveStream),
}

/// The file format around the sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Container {
    Mp3,
    Mp4,
    /// AAC without a container.
    Adts,
    Flac,
    Wav,
    Ogg,
    WebM,
}

impl Container {
    /// From a file extension without the dot, in any case.
    pub fn from_extension(extension: &str) -> Option<Self> {
        Some(match extension.to_ascii_lowercase().as_str() {
            "mp3" => Self::Mp3,
            "m4a" | "mp4" | "m4b" => Self::Mp4,
            "aac" => Self::Adts,
            "flac" => Self::Flac,
            "wav" => Self::Wav,
            "ogg" | "oga" | "opus" => Self::Ogg,
            "webm" | "weba" => Self::WebM,
            _ => return None,
        })
    }
}

/// An address that may contain secrets in every part.
#[derive(Clone)]
pub struct HttpAddress {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub expires: Option<Instant>,
}

/// Creates a new address for the same bytes. It may block, but not longer than a request.
pub type Renew = Arc<dyn Fn() -> Result<HttpAddress, ProviderError> + Send + Sync>;

#[derive(Clone)]
pub struct HttpMedia {
    pub address: HttpAddress,
    pub renew: Option<Renew>,
}

#[derive(Clone, Debug)]
pub struct LiveStream {
    pub address: HttpAddress,
}

impl fmt::Debug for MediaLocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // A path tells who the user is and what they listen to, so it is left out as well.
        f.write_str(match self {
            Self::File(_) => "File(..)",
            Self::Http(_) => "Http(..)",
            Self::Live(_) => "Live(..)",
        })
    }
}

impl fmt::Debug for HttpAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("HttpAddress(..)")
    }
}

impl fmt::Debug for HttpMedia {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "HttpMedia(.., renewable: {})", self.renew.is_some())
    }
}
