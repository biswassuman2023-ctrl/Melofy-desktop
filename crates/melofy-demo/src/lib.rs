//! Generated library: invented albums with drawn covers, a few audible songs and their lyrics.
//! Nothing here comes from a real artist.

mod cover;
mod featured;
mod library;
mod playlists;
mod rng;
mod songs;
mod titles;
mod verses;

pub use library::{ALBUMS, ARTISTS, DemoLibrary, PLAYLISTS, SONGS};
pub use melofy_content::lyrics;
use melofy_content::{color, text};
pub use songs::write_songs;
