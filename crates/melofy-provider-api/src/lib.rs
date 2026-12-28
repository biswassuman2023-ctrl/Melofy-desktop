//! The provider contract: what every source of music can do, in plain types.
//!
//! Nothing here knows a real provider or an HTTP library. No type shows a secret in its debug
//! output, because debug output ends up in logs.

mod error;
mod item;
mod media;
mod provider;

pub use error::ProviderError;
pub use item::{Artwork, ImageFormat, Item, ItemId, ItemKind, LyricLine, Lyrics, Page};
pub use media::{Container, HttpAddress, HttpMedia, LiveStream, MediaHandle, MediaLocation, Renew};
pub use provider::{Capabilities, Capability, Health, Provider, ProviderInfo};
