//! Music from an online service. It uses the same numbers for songs and lists as the library, with
//! the highest bit set. Everything the service has besides songs is a list: the shelves of its
//! front page, albums, artists, playlists, mixes and search results.

use std::sync::Arc;

use crate::{Account, AlbumId, PlaylistId, Problem, SongId};

/// The bit that tells online numbers from those of the library.
pub const ONLINE: u32 = 1 << 31;

macro_rules! online { ($($id:ident),*) => {
    $(impl $id {
        pub fn is_online(self) -> bool {
            self.0 & ONLINE != 0
        }
    })*
} }
online!(SongId, AlbumId, PlaylistId);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListState {
    /// More may come.
    Loading,
    Ready,
    /// What is there stays; nothing more comes until [`Online::reload`].
    Failed(Problem),
}

/// Playlists that come over from Spotify.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Transfer {
    pub running: bool,
    /// Songs in all playlists on this computer, and those that nobody has looked for yet.
    pub total: usize,
    pub left: usize,
    /// Title and artist of songs that the service does not have; the first of them only.
    pub missing: Vec<(String, String)>,
    pub missing_count: usize,
    pub problem: Option<Problem>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    /// Everybody can see it.
    Service,
    /// The history, liked songs, and playlists of the user's account.
    Account,
    /// Kept on this computer, so Melofy may delete it.
    Here,
}

/// No function waits for the network. A list that is asked for the first time is empty and starts
/// to load; [`crate::Library::on_change`] tells when there is more.
pub trait Online: Send + Sync {
    /// "YouTube Music"
    fn name(&self) -> &str;
    /// The front page.
    fn home(&self) -> PlaylistId;
    /// The best results of every kind.
    fn find(&self, text: &str) -> PlaylistId;
    fn find_songs(&self, text: &str) -> PlaylistId;
    /// What the service makes of this beginning. Its lists are searches, named by their text, and
    /// before them perhaps the artist or album that is meant; its songs are those that are meant.
    fn suggestions(&self, text: &str) -> PlaylistId;
    /// An endless mix that begins with this song.
    fn radio(&self, song: SongId) -> Option<PlaylistId>;
    /// The lists inside a list. Its songs come from [`crate::Library::playlist_songs`].
    fn lists(&self, id: PlaylistId) -> Arc<[PlaylistId]>;
    fn state(&self, id: PlaylistId) -> ListState;
    /// True for search results, whose songs do not belong together.
    fn is_search(&self, id: PlaylistId) -> bool;
    fn reload(&self, id: PlaylistId);
    fn account(&self) -> &dyn Account;
    fn owner(&self, id: PlaylistId) -> Owner;
    fn transfer(&self) -> Transfer;
    /// Why the song could not be opened the last time.
    fn problem(&self, song: SongId) -> Option<Problem>;
    /// Why nobody knows yet whether the song has lyrics, if the last look for them failed.
    fn lyrics_problem(&self, song: SongId) -> Option<Problem>;
}
