//! MP3 through LAME (LGPL, developer tool only), and a reader for the tag that states the padding.

use crate::Res;
use crate::pcm::Pcm;
use mp3lame_encoder::{Bitrate, Builder, DualPcm, FlushGap, Mode, MonoPcm, Quality, VbrMode};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rate {
    Cbr192,
    /// LAME's V2, a common setting for music.
    VbrV2,
    Cbr128,
}

/// What the Xing/LAME tag in the first frame says.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LameTag {
    /// Audio frames of 1152 samples, without the tag's own frame.
    pub mp3_frames: u32,
    pub delay: u32,
    pub padding: u32,
}

pub fn name() -> String {
    format!("LAME {} through mp3lame-encoder 0.3.0", mp3lame_encoder::mp3lame_version())
}

pub fn encode(pcm: &Pcm, rate: Rate) -> Res<Vec<u8>> {
    let fail = |e| format!("LAME settings: {e:?}");
    let mut b = Builder::new().ok_or("LAME did not start")?;
    b.set_sample_rate(pcm.rate).map_err(fail)?;
    b.set_output_sample_rate(std::num::NonZeroU32::new(pcm.rate)).map_err(fail)?;
    b.set_num_channels(pcm.channels as u8).map_err(fail)?;
    b.set_mode(if pcm.channels == 2 { Mode::JointStereo } else { Mode::Mono }).map_err(fail)?;
    b.set_quality(Quality::NearBest).map_err(fail)?;
    match rate {
        Rate::Cbr192 | Rate::Cbr128 => {
            b.set_vbr_mode(VbrMode::Off).map_err(fail)?;
            let rate = if rate == Rate::Cbr192 { Bitrate::Kbps192 } else { Bitrate::Kbps128 };
            b.set_brate(rate).map_err(fail)?;
        }
        Rate::VbrV2 => {
            b.set_vbr_mode(VbrMode::Mtrh).map_err(fail)?;
            b.set_vbr_quality(Quality::NearBest).map_err(fail)?;
        }
    }
    b.set_to_write_vbr_tag(true).map_err(fail)?;
    let mut encoder = b.build().map_err(fail)?;

    let planes = pcm.planes();
    let fail = |e| format!("LAME encoder: {e:?}");
    let mut out = Vec::new();
    out.reserve(mp3lame_encoder::max_required_buffer_size(pcm.frames()));
    match planes.as_slice() {
        [mono] => encoder.encode_to_vec(MonoPcm(mono), &mut out),
        [left, right] => encoder.encode_to_vec(DualPcm { left, right }, &mut out),
        _ => return Err("MP3 needs one or two channels".into()),
    }
    .map_err(fail)?;
    out.reserve(7200); // LAME's documented need for a flush.
    encoder.flush_to_vec::<FlushGap>(&mut out).map_err(fail)?;

    // LAME began the file with an empty frame; the finished tag (known only now) takes its place.
    let mut tag = Vec::with_capacity(encoder.lame_tag_size());
    encoder.lame_tag_encode_to_vec(&mut tag).ok_or("LAME made no tag")?;
    // The first audio frame must begin right behind it. (The two headers may differ in the joint
    // stereo bits, which LAME copies from the frame it encoded last.)
    let sync = |bytes: Option<&[u8]>| bytes.is_some_and(|b| b[0] == 0xFF && b[1] >> 5 == 7);
    if !sync(out.get(..2)) || !sync(out.get(tag.len()..tag.len() + 2)) {
        return Err("the place kept for the LAME tag does not fit it".into());
    }
    out[..tag.len()].copy_from_slice(&tag);
    Ok(out)
}

/// Reads the Xing/Info header with LAME's extension from the first frame (MPEG-1 layer 3).
pub fn read_tag(file: &[u8]) -> Option<LameTag> {
    let mono = file.get(3)? >> 6 == 3;
    let at = 4 + if mono { 17 } else { 32 }; // header and side information
    let xing = file.get(at..)?;
    if !matches!(xing.get(..4)?, b"Xing" | b"Info") {
        return None;
    }
    let word = |i: usize| Some(u32::from_be_bytes(xing.get(i..i + 4)?.try_into().ok()?));
    let flags = word(4)?;
    if flags & 1 == 0 {
        return None;
    }
    let mp3_frames = word(8)?;
    // Optional fields: frames 4, bytes 4, seek table 100, quality 4.
    let optional: usize = [4, 4, 100, 4].iter().enumerate().filter(|(i, _)| flags >> i & 1 == 1).map(|(_, n)| n).sum();
    let lame = xing.get(8 + optional..)?;
    if !lame.starts_with(b"LAME") {
        return None;
    }
    // Two 12-bit numbers, 21 bytes into LAME's part.
    let packed = u32::from_be_bytes([0, *lame.get(21)?, *lame.get(22)?, *lame.get(23)?]);
    Some(LameTag { mp3_frames, delay: packed >> 12, padding: packed & 0xFFF })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tag_states_the_exact_length() {
        for channels in [1, 2] {
            for rate in [Rate::Cbr192, Rate::Cbr128, Rate::VbrV2] {
                let pcm = crate::signal::make(44_100, 16, channels).slice(0, 20_011);
                let tag = read_tag(&encode(&pcm, rate).unwrap()).expect("tag");
                assert_eq!(tag.mp3_frames * 1152 - tag.delay - tag.padding, 20_011, "{rate:?} {channels}");
            }
        }
    }

    #[test]
    fn no_tag_in_short_or_foreign_data() {
        assert_eq!(read_tag(&[]), None);
        assert_eq!(read_tag(&[0xFF; 60]), None);
    }
}
