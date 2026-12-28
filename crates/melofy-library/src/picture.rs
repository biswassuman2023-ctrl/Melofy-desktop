//! Album pictures: where they are found, and how an untrusted one is opened.

use std::fs::File;
use std::io::{Cursor, Read};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use image::imageops::FilterType;
use image::{DynamicImage, ImageReader, Limits};
use melofy_api::{Cover, Rgb};
use melofy_content::{color, tags};

/// Scans of a sleeve in print quality stay below this.
const MAX_BYTES: u64 = 20 * 1024 * 1024;
const MAX_SIDE: u32 = 10_000;
/// A picture of 6,000 by 6,000 with four channels needs 144 MB.
const MAX_MEMORY: u64 = 160 * 1024 * 1024;
const NAMES: [&str; 3] = ["cover", "folder", "front"];
const EXTENSIONS: [&str; 4] = ["jpg", "jpeg", "png", "webp"];
/// Side of the small copy from which colours are taken.
const SAMPLE: u32 = 48;

/// The picture inside the song, else a picture file in its folder.
pub fn find(song: &Path) -> Option<DynamicImage> {
    if let Some(picture) = tags::cover(song).and_then(|bytes| open(&bytes)) {
        return Some(picture);
    }
    let folder = song.parent()?;
    NAMES.iter().flat_map(|name| EXTENSIONS.iter().map(move |extension| format!("{name}.{extension}"))).find_map(
        |name| {
            let file = File::open(folder.join(name)).ok()?;
            let mut bytes = Vec::new();
            file.take(MAX_BYTES + 1).read_to_end(&mut bytes).ok()?;
            open(&bytes)
        },
    )
}

/// The bytes are untrusted.
pub fn open(bytes: &[u8]) -> Option<DynamicImage> {
    if bytes.len() as u64 > MAX_BYTES {
        return None;
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_MEMORY);
    // The file is untrusted. A mistake in a decoder must not end the player.
    let picture = catch_unwind(AssertUnwindSafe(|| {
        let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
        reader.limits(limits);
        reader.decode().ok()
    }))
    .ok()??;
    (picture.width() > 0 && picture.height() > 0).then_some(picture)
}

/// A square of at most `side` pixels, cut from the middle. Small pictures are not enlarged here;
/// the graphics card does that better.
pub fn cover(picture: &DynamicImage, side: u32) -> Cover {
    let side = side.clamp(1, picture.width().min(picture.height()));
    let rgba = picture.resize_to_fill(side, side, FilterType::CatmullRom).into_rgba8();
    Cover { side, rgba: rgba.into_raw().into(), fields: colours(picture) }
}

pub fn colours(picture: &DynamicImage) -> [Rgb; 3] {
    let small = picture.thumbnail_exact(SAMPLE, SAMPLE).into_rgb8();
    color::strongest(small.pixels().map(|p| Rgb(p[0], p[1], p[2])))
}
