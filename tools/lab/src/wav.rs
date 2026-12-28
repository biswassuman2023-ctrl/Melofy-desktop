//! WAV writer (RIFF, integer PCM).

use crate::pcm::Pcm;

/// Tail of the PCM sub-format GUID; its first two bytes are the format tag (Microsoft, mmreg.h).
const PCM_GUID_TAIL: [u8; 14] = [0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71];

/// `extensible` writes WAVE_FORMAT_EXTENSIBLE, which programs use for more than 16 bits.
/// Both forms exist in the wild, so the test set has both.
pub fn encode(pcm: &Pcm, extensible: bool) -> Vec<u8> {
    let bytes = usize::from(pcm.bits / 8);
    let mut data = Vec::with_capacity(pcm.samples.len() * bytes);
    for s in &pcm.samples {
        data.extend_from_slice(&s.to_le_bytes()[..bytes]);
    }
    let mut out = header(pcm.rate, pcm.bits, pcm.channels, extensible, data.len() as u32);
    out.extend_from_slice(&data);
    if data.len() % 2 == 1 {
        out.push(0); // RIFF chunks are padded to an even length.
    }
    out
}

/// Header for `data_len` bytes of samples; takes any values, the damaged files need absurd ones.
pub fn header(rate: u32, bits: u16, channels: u16, extensible: bool, data_len: u32) -> Vec<u8> {
    let fmt_len: u32 = if extensible { 40 } else { 16 };
    let align = channels * (bits / 8);
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(4 + 8 + fmt_len + 8 + data_len + data_len % 2).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&fmt_len.to_le_bytes());
    out.extend_from_slice(&(if extensible { 0xFFFEu16 } else { 1 }).to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * u32::from(align)).to_le_bytes());
    out.extend_from_slice(&align.to_le_bytes());
    out.extend_from_slice(&bits.to_le_bytes());
    if extensible {
        out.extend_from_slice(&22u16.to_le_bytes());
        out.extend_from_slice(&bits.to_le_bytes());
        // Front left and right, or front centre for mono.
        out.extend_from_slice(&(if channels == 2 { 3u32 } else { 4 }).to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&PCM_GUID_TAIL);
    }
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_in_the_header_match_the_file() {
        for (extensible, head) in [(false, 44), (true, 68)] {
            let pcm = Pcm { rate: 96_000, bits: 24, channels: 1, samples: vec![1, -2, 3] };
            let file = encode(&pcm, extensible);
            assert_eq!(file.len(), head + 9 + 1);
            assert_eq!(u32::from_le_bytes(file[4..8].try_into().unwrap()) as usize, file.len() - 8);
            assert_eq!(&file[head..head + 6], &[1, 0, 0, 0xFE, 0xFF, 0xFF]);
        }
    }
}
