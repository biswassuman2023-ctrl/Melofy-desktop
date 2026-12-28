use crate::{Artwork, Item, ItemId, Lyrics, MediaHandle, Page, ProviderError};

/// Things that not every provider can do. The interface shows only what is declared.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Capability {
    Search,
    Browse,
    Artwork,
    Lyrics,
}

/// A set of [`Capability`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Capabilities(u8);

impl Capabilities {
    pub const NONE: Self = Self(0);

    pub const fn with(self, capability: Capability) -> Self {
        Self(self.0 | 1 << capability as u8)
    }
    pub const fn has(self, capability: Capability) -> bool {
        self.0 & 1 << capability as u8 != 0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderInfo {
    /// Stable and unique among the configured providers; stored with every reference to a track.
    pub id: String,
    /// For people, for example "Home server".
    pub name: String,
    pub capabilities: Capabilities,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Health {
    Working,
    /// Reachable, but not everything works at the moment.
    Limited,
    NeedsSignIn,
    Offline,
}

/// A configured source of music.
///
/// All calls block, for a limited time. Call them from background threads only.
///
/// An optional operation returns [`ProviderError::Unsupported`] unless it is overridden. Override
/// it exactly when the capability is declared in [`ProviderInfo::capabilities`].
pub trait Provider: Send + Sync {
    /// Answers at once, without input or output.
    fn info(&self) -> &ProviderInfo;

    fn health(&self) -> Health;

    /// One result for each ID, in the same order.
    fn look_up(&self, ids: &[ItemId]) -> Vec<Result<Item, ProviderError>>;

    fn open(&self, id: &ItemId) -> Result<MediaHandle, ProviderError>;

    /// [`Capability::Search`]. At most `limit` items, best first where the source ranks them.
    fn search(&self, _text: &str, _limit: usize) -> Result<Vec<Item>, ProviderError> {
        Err(ProviderError::Unsupported)
    }

    /// [`Capability::Browse`]. The contents of `parent`, or the top level.
    fn list(
        &self,
        _parent: Option<&ItemId>,
        _offset: usize,
        _limit: usize,
    ) -> Result<Page, ProviderError> {
        Err(ProviderError::Unsupported)
    }

    /// [`Capability::Artwork`]. Takes [`Item::artwork`]. `size` is a wish in pixels that the
    /// provider may ignore.
    fn artwork(&self, _id: &ItemId, _size: Option<u32>) -> Result<Artwork, ProviderError> {
        Err(ProviderError::Unsupported)
    }

    /// [`Capability::Lyrics`]. [`ProviderError::NotFound`] if the song has none.
    fn lyrics(&self, _id: &ItemId) -> Result<Lyrics, ProviderError> {
        Err(ProviderError::Unsupported)
    }
}
