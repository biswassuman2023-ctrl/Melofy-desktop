//! `media.json` for the tests and `media.md` for people.

use crate::Res;
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::path::Path;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Manifest {
    pub about: String,
    /// Frame at which every song is cut: part a holds the frames before it, part b the rest.
    pub cut_frame: usize,
    pub files: Vec<Entry>,
    pub damaged: Vec<Damaged>,
    /// Cases that could not be made here, with the reason.
    pub unavailable: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Entry {
    pub file: String,
    pub case: String,
    /// `whole`, `a` or `b`.
    pub part: String,
    pub format: String,
    pub codec: String,
    pub rate: u32,
    /// Bits of the source PCM.
    pub bits: u16,
    pub channels: u16,
    /// Frames of music, without encoder delay and padding.
    pub frames: usize,
    /// Where this part starts in the reference.
    pub first_frame: usize,
    /// Exact PCM of the whole song: raw little-endian f32, always interleaved stereo.
    pub reference: String,
    pub lossless: bool,
    pub encoder: String,
    /// Frames of the decoder's output to drop at the start; `null` if unknown.
    pub delay: Option<u32>,
    /// Frames to drop at the end; `null` if unknown.
    pub padding: Option<u32>,
    /// Frames at the start of the music which the encoder spoiled, so no player can restore them.
    pub spoiled_start: usize,
    /// Whether the file itself lets a player find the exact start and length.
    pub states_padding: bool,
    pub how: String,
    /// Set when our tool, not the encoder, wrote the padding data.
    pub added_by_lab: Option<String>,
    pub bytes: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Damaged {
    pub file: String,
    pub what: String,
    pub bytes: usize,
}

impl Manifest {
    pub fn save(&self, folder: &Path) -> Res<()> {
        crate::put(&folder.join("media.json"), serde_json::to_string_pretty(self)?.as_bytes())?;
        crate::put(&folder.join("media.md"), self.markdown().as_bytes())
    }

    pub fn load(folder: &Path) -> Res<Self> {
        Ok(serde_json::from_slice(&std::fs::read(folder.join("media.json"))?)?)
    }

    fn markdown(&self) -> String {
        let mut out = format!("# Test media\n\n{}\n\nCut at frame {}.\n\n", self.about, self.cut_frame);
        out += "| File | Format | Rate | Bits | Channels | Frames | Delay | Padding | Spoiled at the start | Stated in the file | Encoder | Bytes |\n|---|---|---|---|---|---|---|---|---|---|---|---|\n";
        let number = |n: Option<u32>| n.map_or("unknown".to_owned(), |n| n.to_string());
        for e in &self.files {
            let how = match &e.added_by_lab {
                Some(added) => format!("**added by melofy-lab:** {added}"),
                None => format!("{}: {}", if e.states_padding { "yes" } else { "**no**" }, e.how),
            };
            let _ = writeln!(
                out,
                "| `{}` | {} / {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
                e.file,
                e.format,
                e.codec,
                e.rate,
                e.bits,
                e.channels,
                e.frames,
                number(e.delay),
                number(e.padding),
                e.spoiled_start,
                how,
                e.encoder,
                e.bytes
            );
        }
        if !self.damaged.is_empty() {
            out += "\n## Damaged files (folder `damaged`)\n\n| File | What is wrong | Bytes |\n|---|---|---|\n";
            for d in &self.damaged {
                let _ = writeln!(out, "| `{}` | {} | {} |", d.file, d.what, d.bytes);
            }
        }
        if !self.unavailable.is_empty() {
            out += "\n## Not made\n\n";
            for u in &self.unavailable {
                let _ = writeln!(out, "- {u}");
            }
        }
        out
    }
}
