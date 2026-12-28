//! AAC and ALAC in M4A, made by the encoder built into Windows through `tools/encode-m4a.ps1`.

use crate::cases::{self, PARTS};
use crate::manifest::{Entry, Manifest};
use crate::pcm::Pcm;
use crate::{Res, check, decode, mp4, put, signal, wav};
use std::collections::HashSet;
use std::path::Path;
use std::process::Command;

/// Padding data that our tool adds, because the Windows encoder writes none.
#[derive(Clone, Copy, PartialEq)]
enum Tag {
    None,
    EditList,
    /// With the header moved to the start of the file, so that both layouts are in the set.
    Itunsmpb,
}

struct Song {
    name: &'static str,
    rate: u32,
    bits: u16,
    /// Silent frames put before the music.
    lead_in: usize,
    tag: Tag,
}

/// Windows leaves out the encoder's first packet, so its files have no delay, but their first 1024
/// frames are spoiled. Other encoders keep that packet and state a delay. We get such a file by
/// encoding silence before the music; 2112 frames is the delay Apple documents for its encoder
/// (Technical Note TN2258).
const LEAD_IN: usize = 2112;

const fn song(name: &'static str, rate: u32, bits: u16, lead_in: usize, tag: Tag) -> Song {
    Song { name, rate, bits, lead_in, tag }
}

const AAC: [Song; 5] = [
    song("aac44", 44_100, 16, 0, Tag::None),
    song("aac48", 48_000, 16, 0, Tag::None),
    song("aac44-tagged-end", 44_100, 16, 0, Tag::EditList),
    song("aac44-tagged-elst", 44_100, 16, LEAD_IN, Tag::EditList),
    song("aac44-tagged-smpb", 44_100, 16, LEAD_IN, Tag::Itunsmpb),
];
const ALAC: [Song; 6] = [
    song("alac44-16", 44_100, 16, 0, Tag::None),
    song("alac48-24", 48_000, 24, 0, Tag::None),
    song("alac96-24", 96_000, 24, 0, Tag::None),
    song("alac44-16-tagged-elst", 44_100, 16, 0, Tag::EditList),
    song("alac48-24-tagged-elst", 48_000, 24, 0, Tag::EditList),
    song("alac96-24-tagged-elst", 96_000, 24, 0, Tag::EditList),
];

pub fn make(folder: &Path, manifest: &mut Manifest) -> Res<()> {
    let windows = windows_version();
    for (codec, songs) in [("aac", &AAC[..]), ("alac", &ALAC[..])] {
        let work = folder.join(format!("work-{codec}"));
        std::fs::create_dir_all(&work)?;
        let result = encode_and_add(folder, &work, codec, songs, &windows, manifest);
        std::fs::remove_dir_all(&work)?;
        result?;
    }
    Ok(())
}

/// One PowerShell run per codec: starting it costs more than encoding.
fn encode_and_add(
    folder: &Path,
    work: &Path,
    codec: &str,
    songs: &[Song],
    windows: &str,
    manifest: &mut Manifest,
) -> Res<()> {
    let made: Vec<Pcm> = songs.iter().map(|s| signal::make(s.rate, s.bits, 2)).collect();
    for (song, pcm) in songs.iter().zip(&made) {
        for part in PARTS {
            std::fs::write(
                work.join(format!("{}-{part}.wav", song.name)),
                wav::encode(&with_lead_in(cases::cut(pcm, part).0, song.lead_in), false),
            )?;
        }
    }
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../encode-m4a.ps1");
    let output = Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(script)
        .arg("-Folder")
        .arg(work)
        .args(["-Codec", codec])
        .output()?;
    let lines = String::from_utf8_lossy(&output.stdout);
    let done: HashSet<&str> = lines.lines().filter_map(|l| l.trim().strip_prefix("ok ")).collect();
    for (song, pcm) in songs.iter().zip(&made) {
        if PARTS.iter().any(|part| !done.contains(format!("{}-{part}", song.name).as_str())) {
            let errors = String::from_utf8_lossy(&output.stderr);
            let reason = lines.lines().find(|l| l.starts_with(&format!("failed {}", song.name)));
            manifest.unavailable.push(format!("{}: {}", song.name, reason.unwrap_or(errors.trim())));
            continue;
        }
        cases::write_reference(folder, song.name, pcm)?;
        for part in PARTS {
            let bytes = std::fs::read(work.join(format!("{}-{part}.m4a", song.name)))?;
            let entry = finish(folder, song, part, pcm, bytes).map_err(|e| format!("{}-{part}: {e}", song.name))?;
            manifest.files.push(Entry { encoder: format!("Windows media encoder, {windows}"), ..entry });
        }
        println!("{} written", song.name);
    }
    Ok(())
}

fn with_lead_in(mut pcm: Pcm, frames: usize) -> Pcm {
    let silence = frames * usize::from(pcm.channels);
    pcm.samples.splice(0..0, std::iter::repeat_n(0, silence));
    pcm
}

/// Measures the file, adds the padding data if the case asks for it, and writes it.
fn finish(folder: &Path, song: &Song, part: &str, whole: &Pcm, mut bytes: Vec<u8>) -> Res<Entry> {
    let (pcm, first_frame) = cases::cut(whole, part);
    if mp4::edit_list(&bytes).is_some() || mp4::itunsmpb(&bytes).is_some() {
        return Err("Windows now writes padding data itself; the manifest's texts must be revised".into());
    }
    // The real delay: decode without trimming and see where the music starts.
    let lossless = song.name.starts_with("alac");
    let decoded = decode::decode(bytes.clone(), "m4a", false)?;
    if mp4::coded_frames(&bytes) != Some(decoded.frames() as u64) {
        return Err("the decoder gives another number of frames than the time table".into());
    }
    let music = pcm.to_f32();
    let fit = check::fit(&decoded.samples, &music, 2).ok_or("the decoded file does not match the song")?;
    let delay = u32::try_from(fit.offset).map_err(|_| "the start of the music is missing")?;
    let padding =
        decoded.frames().checked_sub(delay as usize + pcm.frames()).ok_or("the end of the music is missing")? as u32;
    let frames = pcm.frames() as u32;

    let measured = format!("delay {delay} and padding {padding}, measured by decoding with Symphonia");
    let (how, added_by_lab) = match song.tag {
        Tag::None => (
            "Windows writes neither an edit list nor iTunSMPB, and its lengths are rounded up to whole packets"
                .to_owned(),
            None,
        ),
        Tag::EditList => {
            bytes = mp4::with_edit_list(&bytes, delay, frames)?;
            ("edit list (edts/elst)".to_owned(), Some(format!("edit list; {measured}")))
        }
        Tag::Itunsmpb => {
            bytes = mp4::with_moov_first(&mp4::with_itunsmpb(&bytes, delay, padding, u64::from(frames))?)?;
            ("iTunSMPB comment".to_owned(), Some(format!("iTunSMPB comment, and moov moved before mdat; {measured}")))
        }
    };
    let lead_in = if song.lead_in > 0 {
        format!("; {} silent frames were encoded before the music", song.lead_in)
    } else {
        String::new()
    };
    let base = cases::entry(song.name, part, "m4a", &pcm, first_frame);
    put(&folder.join(&base.file), &bytes)?;
    Ok(Entry {
        format: "M4A".into(),
        codec: if lossless { "ALAC" } else { "AAC-LC 192 kbit/s" }.into(),
        lossless,
        delay: Some(delay),
        padding: Some(padding),
        spoiled_start: if song.lead_in == 0 { spoiled_start(&decoded.samples, &music) } else { 0 },
        states_padding: song.tag != Tag::None,
        how,
        added_by_lab: added_by_lab.map(|text| text + &lead_in),
        bytes: bytes.len(),
        ..base
    })
}

/// How far into the music the error stays above anything found in the middle of the song.
/// Only for files without delay.
fn spoiled_start(decoded: &[f32], music: &[f32]) -> usize {
    let errors: Vec<f32> = decoded.iter().zip(music).map(|(a, b)| (a - b).abs()).collect();
    let middle = errors[errors.len() / 4..errors.len() / 4 * 3].iter().copied().fold(0.0, f32::max);
    // Four AAC blocks are searched; the codec's memory is one block.
    errors[..errors.len().min(4096 * 2)].iter().rposition(|&e| e > middle).map_or(0, |i| i / 2 + 1)
}

fn windows_version() -> String {
    let output = Command::new("cmd").args(["/c", "ver"]).output();
    output.map_or_else(|_| "Windows".into(), |o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
}
