//! Decodes files for the check: Symphonia for everything except Opus, which goes to libopus.

use crate::{Res, opus_file};
use std::io::Cursor;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

pub struct Decoded {
    pub channels: usize,
    /// Interleaved.
    pub samples: Vec<f32>,
}

impl Decoded {
    pub fn frames(&self) -> usize {
        self.samples.len() / self.channels.max(1)
    }
}

/// `trim`: let the decoder drop the delay and padding it knows of.
pub fn decode(file: Vec<u8>, extension: &str, trim: bool) -> Res<Decoded> {
    if extension == "opus" {
        let (channels, samples) = opus_file::decode(&file)?;
        return Ok(Decoded { channels, samples });
    }
    let stream = MediaSourceStream::new(Box::new(Cursor::new(file)), Default::default());
    let mut hint = Hint::new();
    hint.with_extension(extension);
    let mut format =
        symphonia::default::get_probe().probe(&hint, stream, FormatOptions::default(), MetadataOptions::default())?;
    let track = format.default_track(TrackType::Audio).ok_or("no audio track")?;
    let id = track.id;
    let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or("no audio parameters")?;
    let options = AudioDecoderOptions::default().gapless(trim);
    let mut decoder = symphonia::default::get_codecs().make_audio_decoder(params, &options)?;
    let mut samples = Vec::new();
    let mut block: Vec<f32> = Vec::new();
    let mut channels = 0;
    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e.into()),
        };
        if packet.track_id != id {
            continue;
        }
        let buffer = decoder.decode(&packet)?;
        channels = buffer.spec().channels().count();
        buffer.copy_to_vec_interleaved(&mut block);
        samples.extend_from_slice(&block);
    }
    Ok(Decoded { channels, samples })
}
