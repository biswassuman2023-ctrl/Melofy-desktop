//! The songs of the test set and how each is encoded.

use crate::manifest::{Entry, Manifest};
use crate::pcm::{Pcm, f32_bytes};
use crate::signal::{self, CUT};
use crate::{Res, flac, mp3, opus_file, put, vorbis, wav};
use std::path::Path;

pub const PARTS: [&str; 3] = ["whole", "a", "b"];

#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Wav { extensible: bool },
    Flac,
    Mp3(mp3::Rate),
    Vorbis,
    Opus { bitrate: i32 },
}

pub struct Case {
    pub name: &'static str,
    pub kind: Kind,
    pub rate: u32,
    pub bits: u16,
    pub channels: u16,
}

const fn case(name: &'static str, kind: Kind, rate: u32, bits: u16, channels: u16) -> Case {
    Case { name, kind, rate, bits, channels }
}

pub const CASES: [Case; 15] = [
    case("wav44-16", Kind::Wav { extensible: false }, 44_100, 16, 2),
    case("wav48-24", Kind::Wav { extensible: false }, 48_000, 24, 2),
    case("wav96-24", Kind::Wav { extensible: true }, 96_000, 24, 2),
    case("wav44-16-mono", Kind::Wav { extensible: false }, 44_100, 16, 1),
    case("flac44-16", Kind::Flac, 44_100, 16, 2),
    case("flac96-24", Kind::Flac, 96_000, 24, 2),
    case("flac48-16-mono", Kind::Flac, 48_000, 16, 1),
    case("flac48-24", Kind::Flac, 48_000, 24, 2),
    case("mp3-44-cbr", Kind::Mp3(mp3::Rate::Cbr192), 44_100, 16, 2),
    case("mp3-48-vbr", Kind::Mp3(mp3::Rate::VbrV2), 48_000, 16, 2),
    case("mp3-44-mono", Kind::Mp3(mp3::Rate::Cbr128), 44_100, 16, 1),
    case("vorbis44", Kind::Vorbis, 44_100, 16, 2),
    case("vorbis48-mono", Kind::Vorbis, 48_000, 16, 1),
    case("opus48", Kind::Opus { bitrate: 160_000 }, 48_000, 16, 2),
    case("opus48-mono", Kind::Opus { bitrate: 96_000 }, 48_000, 16, 1),
];

/// The part of the song and the frame at which it starts.
pub fn cut(song: &Pcm, part: &str) -> (Pcm, usize) {
    match part {
        "a" => (song.slice(0, CUT), 0),
        "b" => (song.slice(CUT, song.frames()), CUT),
        _ => (song.clone(), 0),
    }
}

/// The fields every format fills in the same way.
pub fn entry(case: &str, part: &str, extension: &str, pcm: &Pcm, first_frame: usize) -> Entry {
    Entry {
        file: format!("{case}-{part}.{extension}"),
        case: case.to_owned(),
        part: part.to_owned(),
        rate: pcm.rate,
        bits: pcm.bits,
        channels: pcm.channels,
        frames: pcm.frames(),
        first_frame,
        reference: format!("{case}-whole.f32"),
        ..Entry::default()
    }
}

pub fn write_reference(folder: &Path, case: &str, song: &Pcm) -> Res<()> {
    put(&folder.join(format!("{case}-whole.f32")), &f32_bytes(&song.to_stereo_f32()))
}

/// Encodes one case into `folder` and adds its three files to the manifest.
pub fn make(folder: &Path, case: &Case, manifest: &mut Manifest) -> Res<()> {
    let song = signal::make(case.rate, case.bits, case.channels);
    write_reference(folder, case.name, &song)?;
    for (number, part) in PARTS.into_iter().enumerate() {
        let (pcm, first_frame) = cut(&song, part);
        let (bytes, extension, filled) = encode(case.kind, &pcm, number as u32 + 1)?;
        let base = entry(case.name, part, extension, &pcm, first_frame);
        put(&folder.join(&base.file), &bytes)?;
        manifest.files.push(Entry {
            format: filled.format,
            codec: filled.codec,
            lossless: filled.lossless,
            encoder: filled.encoder,
            delay: filled.delay,
            padding: filled.padding,
            states_padding: true,
            how: filled.how,
            bytes: bytes.len(),
            ..base
        });
    }
    Ok(())
}

fn encode(kind: Kind, pcm: &Pcm, serial: u32) -> Res<(Vec<u8>, &'static str, Entry)> {
    let entry = |format: &str, codec: &str, encoder: String, how: &str| Entry {
        format: format.to_owned(),
        codec: codec.to_owned(),
        encoder,
        how: how.to_owned(),
        delay: Some(0),
        padding: Some(0),
        ..Entry::default()
    };
    Ok(match kind {
        Kind::Wav { extensible } => {
            let how = if extensible { "data size (WAVE_FORMAT_EXTENSIBLE header)" } else { "data size" };
            let e = entry("WAV", "PCM", "melofy-lab".into(), how);
            (wav::encode(pcm, extensible), "wav", Entry { lossless: true, ..e })
        }
        Kind::Flac => {
            let e = entry("FLAC", "FLAC", flac::NAME.into(), "total samples in STREAMINFO");
            (flac::encode(pcm)?, "flac", Entry { lossless: true, ..e })
        }
        Kind::Mp3(rate) => {
            let bytes = mp3::encode(pcm, rate)?;
            let tag = mp3::read_tag(&bytes).ok_or("the MP3 has no LAME tag")?;
            if (tag.mp3_frames * 1152).checked_sub(tag.delay + tag.padding) != Some(pcm.frames() as u32) {
                return Err(format!("the LAME tag does not give the length of the music: {tag:?}").into());
            }
            let codec = match rate {
                mp3::Rate::Cbr192 => "MP3 192 kbit/s CBR",
                mp3::Rate::Cbr128 => "MP3 128 kbit/s CBR",
                mp3::Rate::VbrV2 => "MP3 VBR V2",
            };
            let how = "LAME tag; the numbers are the encoder's, a decoder adds its own 529 frames of delay";
            let e = entry("MP3", codec, mp3::name(), how);
            (bytes, "mp3", Entry { delay: Some(tag.delay), padding: Some(tag.padding), ..e })
        }
        Kind::Vorbis => {
            let bytes = vorbis::encode(pcm, serial as i32)?;
            if opus_file::last_granule(&bytes) != Some(pcm.frames() as u64) {
                return Err("the last Vorbis page does not state the length".into());
            }
            let e = entry("Ogg", "Vorbis quality 6", vorbis::name(&bytes), "granule position of the last page");
            // How far the last block reaches past the end is the decoder's business.
            (bytes, "ogg", Entry { padding: None, ..e })
        }
        Kind::Opus { bitrate } => {
            let (bytes, delay, padding) = opus_file::encode(pcm, bitrate, serial)?;
            let codec = format!("Opus {} kbit/s VBR", bitrate / 1000);
            let e = entry("Ogg", &codec, opus_file::name(), "pre-skip, and granule position of the last page");
            (bytes, "opus", Entry { delay: Some(delay), padding: Some(padding), ..e })
        }
    })
}
