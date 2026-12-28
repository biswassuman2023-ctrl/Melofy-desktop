use std::fmt;
use std::io::{self, ErrorKind};
use std::time::Duration;

/// Why a request failed. No text from the server or the address is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetError {
    /// Not a usable http or https address.
    BadAddress,
    /// Plain HTTP to a computer outside the home network.
    Insecure,
    /// Too many redirects, or one that leads from https to http.
    Redirect,
    /// The name is unknown, or no connection was possible, or it broke.
    Offline,
    TimedOut,
    Tls,
    Malformed,
    TooLarge,
    /// 429 or 503.
    Busy { retry_after: Option<Duration> },
    /// Any other status that is not a success.
    Status(u16),
}

impl fmt::Display for NetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Status(code) => write!(f, "HTTP status {code}"),
            other => write!(f, "{other:?}"),
        }
    }
}

impl std::error::Error for NetError {}

impl From<ureq::Error> for NetError {
    fn from(error: ureq::Error) -> Self {
        use ureq::Error as E;
        match error {
            E::Timeout(_) => Self::TimedOut,
            E::Io(e) => Self::from_io(&e),
            E::BadUri(_) | E::Http(_) => Self::BadAddress,
            E::NativeTls(_) | E::Tls(_) | E::TlsRequired | E::Der(_) | E::Pem(_) => Self::Tls,
            E::Protocol(_) | E::LargeResponseHeader(..) => Self::Malformed,
            E::BodyExceedsLimit(_) => Self::TooLarge,
            _ => Self::Offline,
        }
    }
}

impl NetError {
    fn from_io(error: &io::Error) -> Self {
        match error.kind() {
            ErrorKind::TimedOut | ErrorKind::WouldBlock => Self::TimedOut,
            // Only our own resolver uses this kind, see `guard`.
            ErrorKind::PermissionDenied => Self::Insecure,
            _ => Self::Offline,
        }
    }

    /// The kind that the audio engine understands: it repeats reads after temporary kinds.
    pub(crate) fn io_kind(self) -> ErrorKind {
        match self {
            Self::Offline => ErrorKind::NotConnected,
            Self::TimedOut | Self::Busy { .. } => ErrorKind::TimedOut,
            Self::Status(404 | 410) => ErrorKind::NotFound,
            Self::Status(408 | 425 | 500..=599) => ErrorKind::TimedOut,
            Self::Status(401 | 403) => ErrorKind::PermissionDenied,
            Self::BadAddress | Self::Insecure | Self::Redirect | Self::Tls => {
                ErrorKind::PermissionDenied
            }
            Self::Malformed | Self::TooLarge | Self::Status(_) => ErrorKind::InvalidData,
        }
    }
}
