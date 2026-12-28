//! Ogg Vorbis through `vorbis_rs` (libvorbis with the aoTuV and Lancer changes).

use crate::Res;
use crate::pcm::Pcm;
use std::num::{NonZeroU8, NonZeroU32};
use vorbis_rs::{VorbisBitrateManagementStrategy, VorbisEncoderBuilder};

/// The crate and the library's own name, which it writes into the comment header.
pub fn name(file: &[u8]) -> String {
    let vendor = file.windows(7).position(|w| w == b"\x03vorbis").and_then(|at| {
        let length = u32::from_le_bytes(file.get(at + 7..at + 11)?.try_into().ok()?) as usize;
        file.get(at + 11..at + 11 + length.min(200))
    });
    format!("{} through vorbis_rs 0.5.6", String::from_utf8_lossy(vendor.unwrap_or(b"libvorbis")))
}

pub fn encode(pcm: &Pcm, serial: i32) -> Res<Vec<u8>> {
    let rate = NonZeroU32::new(pcm.rate).ok_or("rate is 0")?;
    let channels = NonZeroU8::new(pcm.channels as u8).ok_or("no channels")?;
    let mut encoder = VorbisEncoderBuilder::new_with_serial(rate, channels, Vec::new(), serial)
        // Quality 6, about 192 kbit/s in stereo: a usual choice for music.
        .bitrate_management_strategy(VorbisBitrateManagementStrategy::QualityVbr { target_quality: 0.6 })
        .build()?;
    let planes = pcm.planes();
    for from in (0..pcm.frames()).step_by(1024) {
        let to = (from + 1024).min(pcm.frames());
        let block: Vec<&[f32]> = planes.iter().map(|p| &p[from..to]).collect();
        encoder.encode_audio_block(&block)?;
    }
    Ok(encoder.finish()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_page_states_the_exact_length() {
        let pcm = crate::signal::make(48_000, 16, 1).slice(0, 30_011);
        let file = encode(&pcm, 7).unwrap();
        assert_eq!(crate::opus_file::last_granule(&file), Some(30_011));
    }
}
