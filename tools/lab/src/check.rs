//! Independent check of the test set: decode every file and hold it against the reference.

use crate::decode::{Decoded, decode};
use crate::manifest::{Entry, Manifest};
use crate::pcm::f32_from_bytes;
use crate::{Res, mp4};
use std::collections::HashMap;
use std::path::Path;

/// Search range for the alignment: more than the delay of any encoder used here (at most 2 blocks
/// of 1024 plus some hundred frames).
const REACH: isize = 4096;
/// Frames compared per offset.
const WINDOW: usize = 8192;
/// Around the cut a lossy codec sees the song break off, so its error there is larger.
/// Two MP3 frames cover the reach of every codec's window here.
const JOIN: usize = 2304;
/// A lossy file that fits worse than this is broken, not just compressed: the measured files lie
/// between -23 and -44 dB.
const WORST_LOSSY_DB: f64 = -20.0;

pub struct Fit {
    /// Decoded frame minus reference frame: 0 is right, positive means delay was left in.
    pub offset: isize,
    /// Largest difference over all frames present on both sides after alignment.
    pub max_error: f32,
    /// Where that is, counted in frames of the music.
    pub worst_frame: usize,
    /// Error in dB relative to the signal.
    pub error_db: f64,
}

/// The offset with the smallest squared difference in the middle of the song.
pub fn fit(decoded: &[f32], reference: &[f32], channels: usize) -> Option<Fit> {
    let left = |s: &[f32]| s.iter().step_by(channels).copied().collect::<Vec<f32>>();
    let (d, r) = (left(decoded), left(reference));
    let window = WINDOW.min(r.len());
    let start = (r.len() - window) / 2;
    let probe = &r[start..start + window];
    let mut best = (f64::MAX, 0);
    for offset in -REACH..=REACH {
        let Some(from) = start.checked_add_signed(offset) else { continue };
        let Some(other) = d.get(from..from + window) else { continue };
        let sum: f32 = other.iter().zip(probe).map(|(a, b)| (a - b) * (a - b)).sum();
        if f64::from(sum) < best.0 {
            best = (f64::from(sum), offset);
        }
    }
    if best.0 == f64::MAX {
        return None;
    }
    let offset = best.1;
    let skip = |n: isize| n.max(0) as usize * channels;
    let pairs = decoded.get(skip(offset)..)?.iter().zip(reference.get(skip(-offset)..)?);
    let (mut max_error, mut worst_frame, mut noise, mut power) = (0.0f32, 0, 0.0f64, 0.0f64);
    for (i, (a, b)) in pairs.enumerate() {
        if (a - b).abs() > max_error {
            (max_error, worst_frame) = ((a - b).abs(), i / channels + skip(-offset) / channels);
        }
        noise += f64::from(a - b).powi(2);
        power += f64::from(*b).powi(2);
    }
    Some(Fit { offset, max_error, worst_frame, error_db: 10.0 * (noise / power).log10() })
}

/// The reference of this part, with as many channels as the file has.
pub fn part_of(reference: &[f32], entry: &Entry) -> Vec<f32> {
    let stereo = &reference[entry.first_frame * 2..(entry.first_frame + entry.frames) * 2];
    if entry.channels == 2 { stereo.to_vec() } else { stereo.iter().step_by(2).copied().collect() }
}

/// Decodes a file and trims it by what the file itself says. Symphonia does that for all formats
/// but M4A, where our own reader finds the padding data.
fn load(folder: &Path, entry: &Entry) -> Res<Decoded> {
    let extension = entry.file.rsplit('.').next().unwrap_or_default();
    let bytes = std::fs::read(folder.join(&entry.file))?;
    let stated = if extension == "m4a" { mp4::edit_list(&bytes).or_else(|| mp4::itunsmpb(&bytes)) } else { None };
    if extension == "m4a" && stated.is_some() != entry.states_padding {
        return Err("the manifest is wrong about the padding data".into());
    }
    let mut decoded = decode(bytes, extension, true)?;
    if let Some(p) = stated {
        trim(&mut decoded, p.delay as usize, p.frames as usize);
    }
    Ok(decoded)
}

fn trim(decoded: &mut Decoded, delay: usize, frames: usize) {
    let c = decoded.channels;
    decoded.samples.drain(..(delay * c).min(decoded.samples.len()));
    decoded.samples.truncate(frames * c);
}

/// Prints the tables. `Ok(false)` if a file is not what the manifest promises.
pub fn run(folder: &Path) -> Res<bool> {
    let manifest = Manifest::load(folder)?;
    let mut all_good = true;
    let mut parts: HashMap<(String, String), Vec<f32>> = HashMap::new();
    println!("| File | Frames of music | Frames decoded | Offset | Max error | At frame | Error dB | Result |");
    println!("|---|---|---|---|---|---|---|---|");
    for entry in &manifest.files {
        let reference = f32_from_bytes(&std::fs::read(folder.join(&entry.reference))?);
        let mut decoded = match load(folder, entry) {
            Ok(decoded) => decoded,
            Err(e) => {
                all_good = false;
                println!("| {} | {} | - | - | - | - | - | FAILED: {e} |", entry.file, entry.frames);
                continue;
            }
        };
        let channels = usize::from(entry.channels);
        // Without padding data the extra frames must be exactly those the manifest warns of.
        let known = |n: Option<u32>| if entry.states_padding { 0 } else { n.unwrap_or(0) as usize };
        let (delay, padding) = (known(entry.delay), known(entry.padding));
        let found = decoded.frames();
        let fit = fit(&decoded.samples, &part_of(&reference, entry), channels);
        let good = decoded.channels == channels
            && found == delay + entry.frames + padding
            && fit.as_ref().is_some_and(|f| {
                f.offset == delay as isize
                    && if entry.lossless { f.max_error == 0.0 } else { f.error_db < WORST_LOSSY_DB }
            });
        all_good &= good;
        let numbers = fit.map_or("- | - | - | -".to_owned(), |f| {
            format!("{} | {:.6} | {} | {:.1}", f.offset, f.max_error, f.worst_frame, f.error_db)
        });
        let result = match (good, entry.states_padding) {
            (false, _) => "DIFFERENT",
            (true, true) => "ok",
            (true, false) => "ok, but the file does not state its padding",
        };
        println!("| {} | {} | {found} | {numbers} | {result} |", entry.file, entry.frames);
        trim(&mut decoded, delay, entry.frames);
        parts.insert((entry.case.clone(), entry.part.clone()), decoded.samples);
    }
    joins(folder, &manifest, &parts)?;
    println!(
        "\n{}",
        if all_good { "All files are as the manifest says." } else { "Some files differ from the manifest." }
    );
    Ok(all_good)
}

/// Part a followed by part b against the whole: the error a perfect player still shows at the cut.
/// Files without padding data are trimmed by the manifest here.
fn joins(folder: &Path, manifest: &Manifest, parts: &HashMap<(String, String), Vec<f32>>) -> Res<()> {
    println!("\n| Case | Largest error near the cut, a then b | Largest error elsewhere |\n|---|---|---|");
    for entry in manifest.files.iter().filter(|e| e.part == "whole") {
        let part = |p: &str| parts.get(&(entry.case.clone(), p.to_owned()));
        let (Some(a), Some(b)) = (part("a"), part("b")) else { continue };
        let reference = part_of(&f32_from_bytes(&std::fs::read(folder.join(&entry.reference))?), entry);
        let joined: Vec<f32> = a.iter().chain(b).copied().collect();
        if joined.len() != reference.len() {
            println!("| {} | {} samples instead of {} | |", entry.case, joined.len(), reference.len());
            continue;
        }
        let cut = manifest.cut_frame * usize::from(entry.channels);
        let reach = JOIN * usize::from(entry.channels);
        let (mut near, mut far) = (0.0f32, 0.0f32);
        for (i, (x, y)) in joined.iter().zip(&reference).enumerate() {
            let worst = if i.abs_diff(cut) <= reach { &mut near } else { &mut far };
            *worst = worst.max((x - y).abs());
        }
        println!("| {} | {near:.6} | {far:.6} |", entry.case);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_shift_and_an_exact_match() {
        let song = crate::signal::make(44_100, 16, 2).slice(0, 30_000).to_f32();
        let same = fit(&song, &song, 2).unwrap();
        assert_eq!((same.offset, same.max_error), (0, 0.0));
        let mut late = vec![0.0; 2112 * 2];
        late.extend_from_slice(&song);
        assert_eq!(fit(&late, &song, 2).unwrap().offset, 2112);
        assert_eq!(fit(&song[10..], &song, 2).unwrap().offset, -5);
    }
}
