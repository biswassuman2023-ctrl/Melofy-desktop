//! Finds music files below a folder and reads what they say about themselves. Changes nothing.

use std::fs::{self, Metadata};
use std::io;
use std::path::Path;
use std::time::UNIX_EPOCH;

use melofy_content::{names, tags};

use crate::store::SongData;

/// The formats of the engine.
const EXTENSIONS: [&str; 10] = ["mp3", "m4a", "m4b", "mp4", "aac", "flac", "wav", "ogg", "oga", "opus"];
/// Artist, album and disc need three levels. Sixteen allow generous sorting and still end loops.
const MAX_DEPTH: usize = 16;
/// Twenty times the library that Melofy is built for.
const MAX_FILES: usize = 1_000_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// Relative to the folder, with `/`.
    pub path: String,
    pub size: u64,
    pub modified: i64,
}

pub struct Walk {
    pub files: Vec<Found>,
    /// False if a part could not be read. Then nothing may be called missing.
    pub complete: bool,
}

/// An error means that the folder itself cannot be read, for example on a disk that is not
/// connected. `go_on` is asked for each folder; `None` is returned if it says no.
pub fn walk(root: &Path, go_on: impl Fn() -> bool) -> io::Result<Option<Walk>> {
    let mut walk = Walk { files: Vec::new(), complete: true };
    let mut waiting = vec![(root.to_path_buf(), String::new(), 0)];
    let mut first = true;
    while let Some((folder, name, depth)) = waiting.pop() {
        if !go_on() {
            return Ok(None);
        }
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(error) if first => return Err(error),
            Err(_) => {
                walk.complete = false;
                continue;
            }
        };
        first = false;
        for entry in entries {
            let Ok((entry, metadata)) = entry.and_then(|entry| Ok((entry.metadata()?, entry)).map(|(m, e)| (e, m)))
            else {
                walk.complete = false;
                continue;
            };
            // Names that are not valid Unicode cannot be stored. Links can lead in circles.
            let Some(own) = entry.file_name().to_str().map(str::to_owned) else { continue };
            if metadata.file_type().is_symlink() {
                continue;
            }
            let path = if name.is_empty() { own } else { format!("{name}/{own}") };
            if metadata.is_dir() {
                if depth < MAX_DEPTH {
                    waiting.push((entry.path(), path, depth + 1));
                }
            } else if is_music(&path) && !is_placeholder(&metadata) {
                if walk.files.len() == MAX_FILES {
                    walk.complete = false;
                    return Ok(Some(walk));
                }
                walk.files.push(Found { path, size: metadata.len(), modified: modified(&metadata) });
            }
        }
    }
    Ok(Some(walk))
}

fn is_music(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    // macOS leaves "._name.mp3" beside each file on foreign disks. They are not music.
    !name.starts_with("._")
        && name
            .rsplit_once('.')
            .is_some_and(|(_, extension)| EXTENSIONS.iter().any(|e| e.eq_ignore_ascii_case(extension)))
}

/// Kept in the cloud only. Reading such a file would download it without asking.
#[cfg(windows)]
fn is_placeholder(metadata: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_OPEN: u32 = 0x4_0000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
    metadata.file_attributes() & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0
}

#[cfg(not(windows))]
fn is_placeholder(_: &Metadata) -> bool {
    false
}

fn modified(metadata: &Metadata) -> i64 {
    let since = metadata.modified().ok().and_then(|time| time.duration_since(UNIX_EPOCH).ok());
    since.map_or(0, |time| time.as_secs() as i64)
}

/// Missing or damaged tags are no error: then the names of file and folder speak.
pub fn read(root: &Path, found: &Found) -> SongData {
    let tags = tags::read(&root.join(&found.path));
    let name = found.path.rsplit('/').next().unwrap_or(&found.path);
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let (track, title) = match tags.title {
        Some(title) => (None, title),
        None => names::track_and_title(stem),
    };
    let small = |number: Option<u32>| number.and_then(|n| u16::try_from(n).ok()).unwrap_or(0);
    SongData {
        path: found.path.clone(),
        size: found.size,
        modified: found.modified,
        title,
        artist: tags.artist,
        album: tags.album,
        album_artist: tags.album_artist,
        year: tags.year.unwrap_or(0),
        disc: small(tags.disc),
        track: small(tags.track.or(track)),
        length: tags.duration.unwrap_or_default(),
    }
}

/// Reads several files at once, in the order given.
pub fn read_all(root: &Path, files: &[&Found], threads: usize) -> Vec<SongData> {
    let part = files.len().div_ceil(threads.max(1)).max(1);
    std::thread::scope(|scope| {
        let parts: Vec<_> = files
            .chunks(part)
            .map(|chunk| scope.spawn(move || chunk.iter().map(|found| read(root, found)).collect::<Vec<_>>()))
            .collect();
        parts.into_iter().flat_map(|part| part.join().unwrap_or_default()).collect()
    })
}
