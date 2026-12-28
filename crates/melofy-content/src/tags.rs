//! Titles, lengths and covers from audio files, read with `lofty`.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::time::Duration;

use lofty::config::ParseOptions;
use lofty::file::{AudioFile, TaggedFile, TaggedFileExt};
use lofty::picture::PictureType;
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey};

use crate::text::clean;

#[derive(Default)]
pub struct Tags {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    /// Who the album is by, if that differs from its songs.
    pub album_artist: Option<String>,
    pub year: Option<u16>,
    pub disc: Option<u32>,
    pub track: Option<u32>,
    pub duration: Option<Duration>,
}

/// Damaged or missing tags are no error: the file may still play.
pub fn read(path: &Path) -> Tags {
    let Some(file) = parse(path, false) else { return Tags::default() };
    let duration = Some(file.properties().duration()).filter(|d| !d.is_zero());
    let Some(tag) = file.primary_tag().or_else(|| file.first_tag()) else {
        return Tags { duration, ..Tags::default() };
    };
    Tags {
        title: tag.title().and_then(|t| clean(&t)),
        artist: tag.artist().and_then(|t| clean(&t)),
        album: tag.album().and_then(|t| clean(&t)),
        album_artist: tag.get_string(ItemKey::AlbumArtist).and_then(clean),
        year: tag.date().map(|date| date.year).filter(|year| (1000..=2999).contains(year)),
        disc: tag.disk().filter(|n| *n > 0),
        track: tag.track().filter(|n| *n > 0),
        duration,
    }
}

/// The front cover inside the file, or else any picture in it.
pub fn cover(path: &Path) -> Option<Vec<u8>> {
    let file = parse(path, true)?;
    let pictures = || file.tags().iter().flat_map(|tag| tag.pictures());
    let front = pictures().find(|p| p.pic_type() == PictureType::CoverFront);
    front.or_else(|| pictures().next()).map(|p| p.data().to_vec())
}

/// Lyrics inside the file. They may be plain text or have times like an `.lrc` file.
pub fn lyrics(path: &Path) -> Option<String> {
    let file = parse(path, false)?;
    let find = |key: ItemKey| file.tags().iter().find_map(|tag| tag.get_string(key).map(str::to_owned));
    find(ItemKey::Lyrics).or_else(|| find(ItemKey::UnsyncLyrics)).filter(|text| !text.trim().is_empty())
}

/// `lofty` limits a single tag item to 16 MB by itself.
fn parse(path: &Path, with_cover: bool) -> Option<TaggedFile> {
    let mut options = ParseOptions::new();
    options.read_cover_art(with_cover);
    // The file is untrusted and the parser large. A mistake in it must not end the player.
    catch_unwind(AssertUnwindSafe(|| {
        Probe::open(path).ok()?.options(options).guess_file_type().ok()?.read().ok()
    }))
    .ok()?
}
