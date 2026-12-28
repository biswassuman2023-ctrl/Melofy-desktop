//! Ogg Opus: libopus packets in an Ogg file, written and read after RFC 7845.

use crate::Res;
use crate::pcm::Pcm;
use ogg::writing::{PacketWriteEndInfo, PacketWriter};
use opus::{Application, Bitrate, Channels};
use std::io::Cursor;

/// 20 ms at 48 kHz, the usual Opus packet.
const PACKET: usize = 960;
/// One second of audio per page, as RFC 7845 recommends at most.
const PACKETS_PER_PAGE: usize = 50;

pub struct OpusHead {
    pub channels: u8,
    pub pre_skip: u16,
    pub gain: i16,
}

pub fn name() -> String {
    format!("{} through opus 0.4.0, muxed by melofy-lab with ogg 0.9.2", opus::version())
}

fn channels(count: u16) -> Res<Channels> {
    match count {
        1 => Ok(Channels::Mono),
        2 => Ok(Channels::Stereo),
        _ => Err("Opus here takes one or two channels".into()),
    }
}

/// The identification header, RFC 7845 section 5.1.
pub fn head_packet(channels: u8, pre_skip: u16, input_rate: u32) -> Vec<u8> {
    let mut p = b"OpusHead".to_vec();
    p.extend_from_slice(&[1, channels]);
    p.extend_from_slice(&pre_skip.to_le_bytes());
    p.extend_from_slice(&input_rate.to_le_bytes());
    p.extend_from_slice(&0i16.to_le_bytes()); // no output gain
    p.push(0); // mapping family 0: mono or stereo
    p
}

pub fn parse_head(p: &[u8]) -> Option<OpusHead> {
    if p.len() < 19 || !p.starts_with(b"OpusHead") {
        return None;
    }
    Some(OpusHead {
        channels: p[9],
        pre_skip: u16::from_le_bytes([p[10], p[11]]),
        gain: i16::from_le_bytes([p[16], p[17]]),
    })
}

/// The comment header, RFC 7845 section 5.2.
fn tags_packet(vendor: &str) -> Vec<u8> {
    let mut p = b"OpusTags".to_vec();
    p.extend_from_slice(&(vendor.len() as u32).to_le_bytes());
    p.extend_from_slice(vendor.as_bytes());
    p.extend_from_slice(&0u32.to_le_bytes());
    p
}

/// Encodes 48 kHz PCM. Returns the file, the pre-skip and the padding at the end.
pub fn encode(pcm: &Pcm, bitrate: i32, serial: u32) -> Res<(Vec<u8>, u32, u32)> {
    if pcm.rate != 48_000 {
        return Err("Opus input must be 48 kHz".into());
    }
    let mut encoder = opus::Encoder::new(pcm.rate, channels(pcm.channels)?, Application::Audio)?;
    encoder.set_bitrate(Bitrate::Bits(bitrate))?;
    encoder.set_vbr(true)?;
    let pre_skip = encoder.get_lookahead()? as usize;
    let c = usize::from(pcm.channels);

    // The decoder's output lags by the pre-skip, so silence follows the song until its last
    // sample has come out.
    let packets = (pre_skip + pcm.frames()).div_ceil(PACKET);
    let mut input = pcm.to_f32();
    input.resize(packets * PACKET * c, 0.0);

    let mut writer = PacketWriter::new(Vec::new());
    writer.write_packet(
        head_packet(pcm.channels as u8, pre_skip as u16, pcm.rate),
        serial,
        PacketWriteEndInfo::EndPage,
        0,
    )?;
    writer.write_packet(tags_packet(opus::version()), serial, PacketWriteEndInfo::EndPage, 0)?;
    for (i, block) in input.chunks(PACKET * c).enumerate() {
        let packet = encoder.encode_vec_float(block, 1275 * 3)?;
        let last = i + 1 == packets;
        let end = match () {
            () if last => PacketWriteEndInfo::EndStream,
            () if (i + 1) % PACKETS_PER_PAGE == 0 => PacketWriteEndInfo::EndPage,
            () => PacketWriteEndInfo::NormalPacket,
        };
        // Position of a page = samples decoded so far, pre-skip included. The last page says less
        // than its packets hold; that is how the end is trimmed (RFC 7845 section 4.4).
        let position = if last { pre_skip + pcm.frames() } else { (i + 1) * PACKET };
        writer.write_packet(packet, serial, end, position as u64)?;
    }
    let padding = packets * PACKET - pre_skip - pcm.frames();
    Ok((writer.into_inner(), pre_skip as u32, padding as u32))
}

/// Decodes with libopus and trims as the file says. For the check only.
pub fn decode(file: &[u8]) -> Res<(usize, Vec<f32>)> {
    let mut reader = ogg::PacketReader::new(Cursor::new(file));
    let head = parse_head(&reader.read_packet_expected()?.data).ok_or("no Opus header")?;
    if head.gain != 0 {
        return Err("unexpected output gain".into());
    }
    if !reader.read_packet_expected()?.data.starts_with(b"OpusTags") {
        return Err("no Opus comments".into());
    }
    let c = usize::from(head.channels);
    let mut decoder = opus::Decoder::new(48_000, channels(u16::from(head.channels))?)?;
    let mut out = Vec::new();
    let mut end = 0;
    let mut block = vec![0.0; 5760 * c]; // 120 ms, the longest packet Opus allows
    while let Some(packet) = reader.read_packet()? {
        let frames = decoder.decode_float(&packet.data, &mut block, false)?;
        out.extend_from_slice(&block[..frames * c]);
        end = packet.absgp_page() as usize;
    }
    out.truncate(end * c);
    out.drain(..(usize::from(head.pre_skip) * c).min(out.len()));
    Ok((c, out))
}

/// Granule position of the last page, straight from the Ogg page header (RFC 3533).
pub fn last_granule(file: &[u8]) -> Option<u64> {
    let at = file.windows(4).rposition(|w| w == b"OggS")?;
    Some(u64::from_le_bytes(file.get(at + 6..at + 14)?.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn head_survives_a_round_trip() {
        let packet = head_packet(2, 312, 44_100);
        assert_eq!(packet.len(), 19);
        let head = parse_head(&packet).unwrap();
        assert_eq!((head.channels, head.pre_skip, head.gain), (2, 312, 0));
        assert!(parse_head(b"OpusHead").is_none());
    }

    #[test]
    fn file_states_the_exact_length() {
        // One frame around a packet border, where trimming mistakes show.
        let whole = crate::signal::make(48_000, 16, 2);
        for frames in [1, 648, 649, 48_000, 50_011] {
            let (file, pre_skip, padding) = encode(&whole.slice(0, frames), 128_000, 1).unwrap();
            assert_eq!(last_granule(&file), Some(frames as u64 + u64::from(pre_skip)));
            assert!((padding as usize) < PACKET);
            assert_eq!(decode(&file).unwrap().1.len(), frames * 2);
        }
    }
}
