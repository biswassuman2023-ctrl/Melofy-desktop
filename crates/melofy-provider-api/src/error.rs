use std::fmt;
use std::io::{self, ErrorKind};
use std::time::Duration;

/// Why a provider could not do something. A closed list without free text: the player decides by
/// the reason, and text from a server could contain secrets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProviderError {
    NotFound,
    NeedsSignIn,
    /// Region, licence or missing rights. The player must never try to get around it.
    NotPermitted,
    Offline,
    /// Try again later, after `retry_after` if the server named a time.
    Busy {
        retry_after: Option<Duration>,
    },
    /// An unknown format, an answer that makes no sense, or a missing capability.
    Unsupported,
}

impl fmt::Display for ProviderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotFound => "not found",
            Self::NeedsSignIn => "needs sign-in",
            Self::NotPermitted => "not permitted",
            Self::Offline => "offline",
            Self::Busy { .. } => "busy",
            Self::Unsupported => "unsupported",
        })
    }
}

impl std::error::Error for ProviderError {}

/// For renewal functions that are called while a song is being read. The kinds are those the
/// engine tells apart: temporary ones are tried again, the others end the song.
impl From<ProviderError> for io::Error {
    fn from(error: ProviderError) -> Self {
        let kind = match error {
            ProviderError::NotFound => ErrorKind::NotFound,
            ProviderError::NeedsSignIn | ProviderError::NotPermitted => ErrorKind::PermissionDenied,
            ProviderError::Offline | ProviderError::Busy { .. } => ErrorKind::TimedOut,
            ProviderError::Unsupported => ErrorKind::InvalidData,
        };
        kind.into()
    }
}
