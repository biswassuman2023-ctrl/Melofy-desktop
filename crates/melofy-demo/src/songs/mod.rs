//! The few entries of the library that can be heard: a small synthesiser and its scores.

mod effects;
mod pieces;
mod score;
mod synth;
mod wave;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::{fs, io, thread};

use melofy_api::SongId;

use pieces::Piece;

/// One audio file. The song IDs are the first ones of the library: "Paper Lanterns" has eight
/// songs (0 to 7), and "Low Tide Radio" follows (8 to 12).
pub struct Made {
    pub song: SongId,
    pub file: &'static str,
    pub seconds: u16,
}

const fn made(song: u32, seconds: u16, file: &'static str) -> Made {
    Made { song: SongId(song), file, seconds }
}

/// In the order of the album, "Low Tide Radio" first. 826 seconds are 146 MB.
pub const MADE: [Made; 8] = [
    made(8, 112, "low-tide-radio-1-breakwater.wav"),
    made(9, 210, "low-tide-radio-2-low-tide-radio.wav"),
    made(10, 88, "low-tide-radio-3-ferry-in-fog.wav"),
    made(11, 111, "low-tide-radio-4-signal-loss.wav"),
    made(12, 117, "low-tide-radio-5-lamplight-on-wet-sand.wav"),
    made(0, 64, "paper-lanterns-1-paper-lanterns.wav"),
    made(1, 60, "paper-lanterns-2-tin-roof-first-rain.wav"),
    made(2, 64, "paper-lanterns-3-thread-and-candle.wav"),
];

pub const RATE: u32 = 44_100;
/// RIFF header with one `fmt ` and one `data` chunk.
const HEADER_BYTES: u64 = 44;
const FRAME_BYTES: u64 = 4;

impl Made {
    pub fn frames(&self) -> u64 {
        u64::from(self.seconds) * u64::from(RATE)
    }

    fn file_bytes(&self) -> u64 {
        HEADER_BYTES + self.frames() * FRAME_BYTES
    }

    /// Complete files only: a wrong size means an old version or an interrupted copy.
    fn exists_in(&self, folder: &Path) -> bool {
        folder.join(self.file).metadata().is_ok_and(|m| m.is_file() && m.len() == self.file_bytes())
    }
}

/// Asked again on every call, so that files made after the start are noticed.
pub fn existing_file(folder: &Path, song: SongId) -> Option<PathBuf> {
    let made = MADE.iter().find(|m| m.song == song)?;
    made.exists_in(folder).then(|| folder.join(made.file))
}

/// More would not be faster, and the user has other work for the processor.
const THREADS: usize = 4;

/// Writes the songs as WAV files (44.1 kHz, 16 bit, stereo) into `folder`, which is created if
/// needed. Files that are already there and complete are kept. Returns the paths of all eight.
pub fn write_songs(folder: &Path) -> io::Result<Vec<PathBuf>> {
    fs::create_dir_all(folder)?;
    let missing: Vec<Piece> =
        pieces::all().into_iter().filter(|p| !p.songs.iter().all(|i| MADE[*i].exists_in(folder))).collect();
    let next = AtomicUsize::new(0);
    let work = || -> io::Result<()> {
        while let Some(piece) = missing.get(next.fetch_add(1, Relaxed)) {
            write_piece(piece, folder)?;
        }
        Ok(())
    };
    thread::scope(|scope| {
        let workers: Vec<_> = (0..THREADS.min(missing.len())).map(|_| scope.spawn(work)).collect();
        workers.into_iter().try_for_each(|w| w.join().unwrap_or_else(|_| Err(io::Error::other("a worker failed"))))
    })?;
    Ok(MADE.iter().map(|m| folder.join(m.file)).collect())
}

/// One continuous stretch of music, cut into the files of its songs.
fn write_piece(piece: &Piece, folder: &Path) -> io::Result<()> {
    let mut player = synth::Player::new(&piece.score, piece.seconds());
    for made in piece.songs.iter().map(|i| &MADE[*i]) {
        // Under its real name only when complete.
        let (path, unfinished) = (folder.join(made.file), folder.join(format!("{}.part", made.file)));
        wave::write(&unfinished, made.frames(), |left, right| player.fill(left, right))?;
        fs::rename(unfinished, path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::verses;

    #[test]
    fn songs_fit_the_limits() {
        assert!(MADE.iter().map(Made::file_bytes).sum::<u64>() < 150_000_000);
        assert!(MADE.iter().all(|m| (60..=210).contains(&m.seconds)));
        let mut cut: Vec<usize> = pieces::all().iter().flat_map(|p| p.songs.iter().copied()).collect();
        cut.sort_unstable();
        assert_eq!(cut, (0..MADE.len()).collect::<Vec<_>>());
    }

    #[test]
    fn every_word_of_the_title_song_has_its_tone() {
        let lyrics = verses::lyrics(MADE[1].song).unwrap();
        assert_eq!(lyrics.lines.len(), pieces::RADIO_MELODY.len());
        for (line, melody) in lyrics.lines.iter().zip(pieces::RADIO_MELODY) {
            assert_eq!(line.words.len(), melody.len(), "{}", line.text);
        }
    }

    #[test]
    fn notes_are_in_order_and_inside_their_piece() {
        for piece in pieces::all() {
            let end = f64::from(piece.seconds());
            assert!(piece.score.notes.is_sorted_by(|a, b| a.start <= b.start));
            assert!(piece.score.notes.iter().all(|n| n.start >= 0.0 && n.start + n.length <= end + 0.5));
        }
    }

    /// The same music, whatever the size of the blocks it is asked for.
    #[test]
    fn sound_does_not_depend_on_block_sizes() {
        let piece = &pieces::all()[4];
        let play = |sizes: &[usize]| {
            let mut player = synth::Player::new(&piece.score, piece.seconds());
            let mut all = Vec::new();
            for size in sizes.iter().cycle() {
                let (mut l, mut r) = (vec![0.0; *size], vec![0.0; *size]);
                player.fill(&mut l, &mut r);
                all.extend(l.into_iter().zip(r));
                if all.len() > 100_000 {
                    break;
                }
            }
            all.truncate(100_000);
            all
        };
        assert!(play(&[1024]) == play(&[1, 700, 333, 1024]));
    }
}
