//! FLAC through `flacenc`.

use crate::Res;
use crate::pcm::Pcm;
use flacenc::component::BitRepr;
use flacenc::error::Verify;

pub const NAME: &str = "flacenc 0.5.1";

pub fn encode(pcm: &Pcm) -> Res<Vec<u8>> {
    let config = flacenc::config::Encoder::default().into_verified().map_err(|e| format!("FLAC settings: {e:?}"))?;
    let source = flacenc::source::MemSource::from_samples(
        &pcm.samples,
        usize::from(pcm.channels),
        usize::from(pcm.bits),
        pcm.rate as usize,
    );
    let stream = flacenc::encode_with_fixed_block_size(&config, source, config.block_size)
        .map_err(|e| format!("FLAC encoder: {e:?}"))?;
    let mut sink = flacenc::bitsink::ByteSink::new();
    stream.write(&mut sink).map_err(|e| format!("FLAC writer: {e:?}"))?;
    let mut file = sink.as_slice().to_vec();
    correct_min_block(&mut file)?;
    Ok(file)
}

/// flacenc counts the short last block in STREAMINFO's smallest block size, but RFC 9639 section
/// 8.2 leaves that block out. With two different sizes there, a reader takes the file for one with
/// variable blocks, finds frames that say "fixed", and Symphonia rejects them all.
fn correct_min_block(file: &mut [u8]) -> Res<()> {
    // "fLaC", 4 bytes of block header, then the smallest and the largest block size.
    let sizes = file.get_mut(8..12).ok_or("FLAC file too short")?;
    sizes.copy_within(2..4, 0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_length_comes_back_bit_by_bit() {
        // Whole blocks, a short last block, and less than one block.
        for (frames, bits, channels) in [(8192, 16, 2), (9001, 24, 2), (9001, 16, 1), (1000, 16, 2)] {
            let pcm = crate::signal::make(48_000, bits, channels).slice(0, frames);
            let decoded = crate::decode::decode(encode(&pcm).unwrap(), "flac", true).unwrap();
            assert_eq!(decoded.samples, pcm.to_f32());
        }
    }
}
