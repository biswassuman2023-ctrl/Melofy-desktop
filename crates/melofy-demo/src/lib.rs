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

use melofy_content::{color, text};
pub use melofy_content::lyrics;
pub use library::{ALBUMS, ARTISTS, DemoLibrary, PLAYLISTS, SONGS};
pub use songs::write_songs;
