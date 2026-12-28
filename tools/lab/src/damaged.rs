//! Broken files for the engine's error tests. A player must explain them and go on, never hang.

use crate::manifest::{Damaged, Manifest};
use crate::signal::{self, Random};
use crate::{Res, put, wav};
use std::path::Path;

/// Noise overwrites this much in the middle: several FLAC or MP3 frames, but not the whole song.
const NOISE_BYTES: usize = 4096;
/// Any fixed value; it keeps the files the same on every run.
const SEED: u64 = 1977;

struct Writer<'a> {
    folder: &'a Path,
    manifest: &'a mut Manifest,
}

impl Writer<'_> {
    fn add(&mut self, file: &str, what: &str, bytes: &[u8]) -> Res<()> {
        put(&self.folder.join("damaged").join(file), bytes)?;
        self.manifest.damaged.push(Damaged {
            file: format!("damaged/{file}"),
            what: what.to_owned(),
            bytes: bytes.len(),
        });
        Ok(())
    }

    fn read(&self, file: &str) -> Res<Vec<u8>> {
        Ok(std::fs::read(self.folder.join(file)).map_err(|e| format!("{file}: {e}"))?)
    }
}

fn noise(random: &mut Random, length: usize) -> Vec<u8> {
    (0..length).map(|_| random.next() as u8).collect()
}

fn cut_off(bytes: &[u8]) -> &[u8] {
    &bytes[..bytes.len() * 6 / 10]
}

fn with_noise_inside(bytes: &[u8]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    let from = out.len().saturating_sub(NOISE_BYTES) / 2;
    let to = (from + NOISE_BYTES).min(out.len());
    out[from..to].copy_from_slice(&noise(&mut Random::new(SEED), to - from));
    out
}

/// Call after the normal files exist: most of these are made from them.
pub fn make(folder: &Path, manifest: &mut Manifest) -> Res<()> {
    std::fs::create_dir_all(folder.join("damaged"))?;
    let mut w = Writer { folder, manifest };
    let flac = w.read("flac44-16-whole.flac")?;
    let mp3 = w.read("mp3-44-cbr-whole.mp3")?;
    let ogg = w.read("vorbis44-whole.ogg")?;
    let opus = w.read("opus48-whole.opus")?;

    w.add("empty.flac", "empty file", &[])?;
    w.add("text.mp3", "plain text named .mp3", "This is a note, not a song.\n".repeat(200).as_bytes())?;
    w.add("flac-named.mp3", "a good FLAC file named .mp3", &flac)?;
    w.add("mp3-named.wav", "a good MP3 file named .wav", &mp3)?;
    w.add("cut-off.flac", "FLAC cut off at 60 % of its bytes", cut_off(&flac))?;
    w.add("cut-off.mp3", "MP3 cut off at 60 % of its bytes", cut_off(&mp3))?;
    w.add("cut-off.ogg", "Ogg Vorbis cut off at 60 % of its bytes", cut_off(&ogg))?;
    w.add("cut-off.opus", "Ogg Opus cut off at 60 % of its bytes", cut_off(&opus))?;
    w.add("noise-inside.flac", "FLAC with 4096 bytes of noise in the middle", &with_noise_inside(&flac))?;
    w.add("noise-inside.mp3", "MP3 with 4096 bytes of noise in the middle", &with_noise_inside(&mp3))?;

    // The Windows encoder may be missing, and with it these files.
    for (from, to, what) in [
        ("aac44-whole.m4a", "cut-off.m4a", "AAC in M4A, header at the end, cut off at 60 %: the header is gone"),
        (
            "aac44-tagged-smpb-whole.m4a",
            "cut-off-header-first.m4a",
            "AAC in M4A, header at the start, cut off at 60 %: the audio ends early",
        ),
    ] {
        match w.read(from) {
            Ok(bytes) => w.add(to, what, cut_off(&bytes))?,
            Err(e) => w.manifest.unavailable.push(format!("damaged/{to}: {e}")),
        }
    }

    let song = signal::make(44_100, 16, 2).slice(0, 44_100);
    let samples = wav::encode(&song, false).split_off(44); // without the plain 44-byte header
    let promise = |length: u32| [wav::header(44_100, 16, 2, false, length), samples.clone()].concat();
    w.add(
        "promises-more.wav",
        "WAV whose header promises four times the data that exists",
        &promise(samples.len() as u32 * 4),
    )?;
    w.add(
        "absurd-header.wav",
        "WAV header with 0 channels and 0 Hz",
        &[wav::header(0, 16, 0, false, samples.len() as u32), samples.clone()].concat(),
    )?;

    let mut random = Random::new(SEED + 1);
    for (file, start) in [
        ("random.flac", &b"fLaC"[..]),
        ("random.ogg", b"OggS"),
        ("random.mp3", b"ID3"),
        ("random.m4a", b"\0\0\0\x18ftyp"),
    ] {
        let what = format!(
            "random bytes after a valid \"{}\"",
            String::from_utf8_lossy(&start[start.len().saturating_sub(4)..])
        );
        w.add(file, &what, &[start, &noise(&mut random, 65_536)].concat())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_changes_only_the_middle() {
        let good = vec![0u8; 10_000];
        let bad = with_noise_inside(&good);
        assert_eq!(bad.len(), good.len());
        assert!(bad[..2952].iter().chain(&bad[2952 + NOISE_BYTES..]).all(|&b| b == 0));
        assert!(bad[2952..2952 + NOISE_BYTES].iter().filter(|&&b| b != 0).count() > 4000);
        assert_eq!(cut_off(&good).len(), 6000);
    }
}
