//! Opens one song and decodes it to stereo float samples on an exact timeline.
//!
//! Frame 0 is the first *real* sample: encoder delay and padding are already removed. Every block
//! carries its position, so lost packets become silence of the right length instead of moving
//! everything after them.

use std::collections::VecDeque;
use std::io;

use rusty_opus::OpusDecoder;
use symphonia::core::audio::GenericAudioBufferRef;
use symphonia::core::codecs::CodecParameters;
use symphonia::core::codecs::audio::well_known::{
    CODEC_ID_AAC, CODEC_ID_ALAC, CODEC_ID_FLAC, CODEC_ID_MP3, CODEC_ID_OPUS, CODEC_ID_VORBIS,
};
use symphonia::core::codecs::audio::{AudioCodecId, AudioCodecParameters, AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::well_known::FORMAT_ID_MKV;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::packet::Packet;
use symphonia::core::units::{TimeBase, Timestamp};

use crate::padding::{self, Padding};
use crate::source::{Patient, Reason, reason_of};

/// Rates the engine accepts: from telephone quality to the highest studio rate in use.
const RATES: std::ops::RangeInclusive<u32> = 8_000..=384_000;
const MAX_CHANNELS: usize = 8;
/// A longer hole is a jump in time rather than lost packets, and is not filled with silence.
const MAX_FILL_SECONDS: i64 = 10;
/// The largest Opus packet: 120 ms at 48 kHz (RFC 6716).
const OPUS_MAX_FRAMES: usize = 5760;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info {
    pub rate: u32,
    /// Real frames according to the file, if it says so.
    pub frames: Option<u64>,
    pub seekable: bool,
    pub codec: &'static str,
}

pub enum Step {
    /// Stereo samples were appended to the buffer, or the packet had none to give.
    Audio,
    /// The same, but a hole in the song before them was filled with silence.
    Patched,
    /// The packet was unusable. Decoding may go on.
    Skipped,
    End,
}

enum Codec {
    Library(Box<dyn AudioDecoder>),
    Opus(Box<OpusDecoder>, usize),
}

pub struct Decoder {
    format: Box<dyn FormatReader>,
    codec: Codec,
    codec_id: AudioCodecId,
    track: u32,
    base: TimeBase,
    info: Info,
    /// Set for songs in MP4 and for Opus, where nobody else removes the delay.
    padding: Option<Padding>,
    /// Next frame of the song that the caller has not received yet.
    position: u64,
    /// Where the next packet begins if nothing is missing. Unknown at the start and after a seek.
    expected: Option<i64>,
    /// The first packet of a WebM file, whose reader passes over it when it goes back to the start.
    opening: Option<Packet>,
    /// Read already, but not decoded.
    pending: VecDeque<Packet>,
    scratch: Vec<f32>,
}

fn reason(error: Error) -> Reason {
    match error {
        Error::IoError(e) => reason_of(&e),
        Error::Unsupported(_) => Reason::Unsupported,
        _ => Reason::Damaged,
    }
}

impl Decoder {
    pub fn open(mut source: Patient) -> Result<Self, Reason> {
        use std::io::{Seek, SeekFrom};
        use symphonia::core::io::MediaSource;

        if source.byte_len() == Some(0) {
            return Err(Reason::Empty);
        }
        let seekable = source.is_seekable();
        let mp4 = if seekable {
            let mut head = [0u8; 12];
            let n = read_up_to(&mut source, &mut head).map_err(|e| reason_of(&e))?;
            if n == 0 {
                return Err(Reason::Empty);
            }
            source.seek(SeekFrom::Start(0)).map_err(|e| reason_of(&e))?;
            &head[4..8] == b"ftyp"
        } else {
            false
        };
        let stated = if mp4 {
            let p = padding::read_mp4(&mut source).unwrap_or(None);
            source.seek(SeekFrom::Start(0)).map_err(|e| reason_of(&e))?;
            p
        } else {
            None
        };

        let stream = MediaSourceStream::new(Box::new(source), Default::default());
        // No hint on purpose: the name of a file is not evidence of its content.
        let mut format = symphonia::default::get_probe()
            .probe(&Hint::new(), stream, FormatOptions::default(), Default::default())
            .map_err(|e| match e {
                Error::IoError(e) if e.kind() != io::ErrorKind::UnexpectedEof => reason_of(&e),
                _ => Reason::NotAudio,
            })?;

        let track = format.default_track(TrackType::Audio).ok_or(Reason::NotAudio)?.clone();
        let Some(CodecParameters::Audio(params)) = &track.codec_params else {
            return Err(Reason::Unsupported);
        };
        let params = params.clone();
        let codec_id = params.codec;
        let codec = make_codec(&params)?;
        let rate = params.sample_rate.ok_or(Reason::Unsupported)?;
        if !RATES.contains(&rate) {
            return Err(Reason::Unsupported);
        }
        let base = track.time_base.or_else(|| TimeBase::try_from_recip(rate));
        let base = base.ok_or(Reason::Unsupported)?;
        let counted = track.num_frames.or_else(|| {
            let d = track.duration?;
            Some(rescale(d.get() as i64, base, rate).max(0) as u64)
        });
        // WebM states only the length of the whole file.
        let counted = counted.or_else(|| {
            let whole = format.media_info();
            Some(rescale(i64::try_from(whole.duration?.get()).ok()?, whole.time_base?, rate).max(0) as u64)
        });
        let mut opening = None;
        let padding = match codec_id {
            CODEC_ID_AAC | CODEC_ID_ALAC => stated.map(|p| p.at_rate(rate)),
            // Time stamps in Ogg Opus count the pre-skip as well (RFC 7845, section 4.3).
            CODEC_ID_OPUS if format.format_info().format == FORMAT_ID_MKV => {
                opening = format.next_packet().map_err(reason)?;
                let first = opening.as_ref().map_or(0, |packet| rescale(packet.pts.get(), base, rate));
                Some(Padding {
                    delay: (webm_delay(params.extra_data.as_deref()) + first).max(0) as u64,
                    frames: counted,
                })
            }
            CODEC_ID_OPUS => {
                let delay = u64::from(track.delay.unwrap_or(0));
                Some(Padding { delay, frames: counted.map(|n| n.saturating_sub(delay)) })
            }
            _ => None,
        };
        let frames = padding.and_then(|p| p.frames).or(counted).filter(|&n| n > 0);
        let track = track.id;
        Ok(Self {
            info: Info { rate, frames, seekable, codec: codec_name(codec_id) },
            format,
            codec,
            codec_id,
            track,
            base,
            padding,
            position: 0,
            expected: None,
            pending: opening.iter().cloned().collect(),
            opening,
            scratch: Vec::new(),
        })
    }

    pub fn info(&self) -> Info {
        self.info
    }

    pub fn position(&self) -> u64 {
        self.position
    }

    /// Decodes one packet and appends its new samples to `out`. Packets before the current position
    /// are decoded, which warms up the codec, but not returned.
    pub fn step(&mut self, out: &mut Vec<f32>) -> Result<Step, Reason> {
        let packet = match self.pending.pop_front().map_or_else(|| self.format.next_packet(), |packet| Ok(Some(packet)))
        {
            Ok(Some(p)) => p,
            Ok(None) => return Ok(Step::End),
            Err(Error::IoError(e)) if e.kind() == io::ErrorKind::UnexpectedEof => {
                return Ok(Step::End);
            }
            Err(Error::DecodeError(_)) => return Ok(Step::Skipped),
            Err(e) => return Err(reason(e)),
        };
        if packet.track_id != self.track {
            return Ok(Step::Audio);
        }
        let first = self.first_frame(&packet);
        let limit = self.padding.and_then(|p| p.frames).unwrap_or(u64::MAX);
        self.scratch.clear();
        match self.codec.decode(&packet, &mut self.scratch) {
            Ok(()) => {}
            Err(Error::DecodeError(_) | Error::IoError(_)) => return Ok(Step::Skipped),
            Err(e) => return Err(reason(e)),
        }
        let have = (self.scratch.len() / 2) as i64;
        let first = self.exact(first);
        self.expected = Some(first + have);
        let from = first.max(self.position as i64);
        let to = (first + have).min(i64::try_from(limit).unwrap_or(i64::MAX));
        if to <= from {
            return Ok(Step::Audio);
        }
        let hole = from - self.position as i64;
        if hole > 0 && hole <= MAX_FILL_SECONDS * i64::from(self.info.rate) {
            out.resize(out.len() + hole as usize * 2, 0.0);
        }
        let (a, b) = ((from - first) as usize * 2, (to - first) as usize * 2);
        out.extend(self.scratch[a..b].iter().map(|s| if s.is_finite() { *s } else { 0.0 }));
        // A song may begin late, but a hole further inside means that something was lost.
        let lost = hole > 0 && self.position > 0;
        self.position = to as u64;
        Ok(if lost { Step::Patched } else { Step::Audio })
    }

    /// Song frame of the first sample that the codec returns for this packet.
    fn first_frame(&self, packet: &Packet) -> i64 {
        // The time stamp counts from the first decoded sample, the trimmed ones included. Trimmed
        // samples are not returned, so they are added again.
        let at = packet.pts.get() + packet.trim_start.get() as i64;
        rescale(at, self.base, self.info.rate) - self.padding.map_or(0, |p| p.delay as i64)
    }

    /// WebM rounds its time stamps to milliseconds. Taken literally, that would tear small holes
    /// between packets that belong together.
    fn exact(&self, stamped: i64) -> i64 {
        let tick = rescale(1, self.base, self.info.rate);
        self.expected.filter(|expected| tick > 1 && (stamped - expected).abs() <= 2 * tick).unwrap_or(stamped)
    }

    /// Continues at `frame`. The next samples from [`step`](Self::step) start exactly there.
    pub fn seek(&mut self, frame: u64) -> Result<(), Reason> {
        // Codecs that carry state between packets need a run-up before the target.
        let run_up = match self.codec_id {
            // 80 ms, required by RFC 7845, section 4.6. The reader of WebM may stop one packet later.
            CODEC_ID_OPUS => 3_840 + if self.opening.is_some() { 960 } else { 0 },
            CODEC_ID_MP3 => 1152 * 10, // the bit reservoir reaches back at most 511 bytes, nine frames at 32 kbit/s
            CODEC_ID_AAC => 1024 * 3,  // one overlapping frame, plus one for the seek table's rounding
            CODEC_ID_VORBIS => 8192 * 2, // two of the longest blocks
            _ => 0,
        };
        let delay = self.padding.map_or(0, |p| p.delay);
        let start = (frame + delay).saturating_sub(run_up) as i64;
        let ts = Timestamp::new(unscale(start, self.base, self.info.rate));
        let to = SeekTo::Timestamp { ts, track_id: self.track };
        self.format.seek(SeekMode::Accurate, to).map_err(reason)?;
        self.codec.reset()?;
        self.position = frame;
        self.expected = None;
        self.pending.clear();
        if let Some(opening) = self.opening.as_ref().filter(|opening| ts <= opening.pts.max(Timestamp::new(0))) {
            let next = self.format.next_packet().map_err(reason)?;
            let again = next.as_ref().is_none_or(|next| next.pts > opening.pts);
            self.pending.extend(again.then(|| opening.clone()).into_iter().chain(next));
        }
        Ok(())
    }
}

/// Samples before the music, from the Opus header that WebM carries along (RFC 7845, section 5.1).
/// The reader has already taken off whole milliseconds of it, which show in the first time stamp.
fn webm_delay(header: Option<&[u8]>) -> i64 {
    let stated = header.filter(|h| h.starts_with(b"OpusHead")).and_then(|h| h.get(10..12));
    stated.map_or(0, |bytes| i64::from(u16::from_le_bytes([bytes[0], bytes[1]])))
}

fn read_up_to(src: &mut impl io::Read, buf: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match src.read(&mut buf[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(n)
}

/// Time stamp to frames, rounded to the nearest.
fn rescale(ts: i64, base: TimeBase, rate: u32) -> i64 {
    let num = i128::from(ts) * i128::from(base.numer.get()) * i128::from(rate);
    let den = i128::from(base.denom.get());
    ((2 * num + den).div_euclid(2 * den)) as i64
}

/// Frames to time stamp, rounded down.
fn unscale(frame: i64, base: TimeBase, rate: u32) -> i64 {
    let num = i128::from(frame) * i128::from(base.denom.get());
    (num / (i128::from(base.numer.get()) * i128::from(rate))) as i64
}

fn make_codec(params: &AudioCodecParameters) -> Result<Codec, Reason> {
    let channels = params.channels.as_ref().map_or(2, |c| c.count());
    if channels == 0 || channels > MAX_CHANNELS {
        return Err(Reason::Unsupported);
    }
    if params.codec == CODEC_ID_OPUS {
        if channels > 2 {
            return Err(Reason::Unsupported);
        }
        let decoder = OpusDecoder::new(48_000, channels).map_err(|_| Reason::Unsupported)?;
        return Ok(Codec::Opus(Box::new(decoder), channels));
    }
    symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map(Codec::Library)
        .map_err(|_| Reason::Unsupported)
}

impl Codec {
    fn decode(&mut self, packet: &Packet, out: &mut Vec<f32>) -> Result<(), Error> {
        match self {
            Codec::Library(decoder) => {
                let buffer = decoder.decode(packet)?;
                to_stereo(&buffer, out);
            }
            Codec::Opus(decoder, channels) => {
                let mut pcm = vec![0.0f32; OPUS_MAX_FRAMES * *channels];
                let n =
                    decoder.decode(&packet.data, OPUS_MAX_FRAMES, &mut pcm).map_err(|_| Error::DecodeError("opus"))?;
                let start = (packet.trim_start.get() as usize).min(n);
                let end = n.saturating_sub(packet.trim_end.get() as usize).max(start);
                fold(&pcm[start * *channels..end * *channels], *channels, out);
            }
        }
        Ok(())
    }

    fn reset(&mut self) -> Result<(), Reason> {
        match self {
            Codec::Library(decoder) => decoder.reset(),
            Codec::Opus(decoder, channels) => {
                **decoder = OpusDecoder::new(48_000, *channels).map_err(|_| Reason::Internal)?;
            }
        }
        Ok(())
    }
}

fn to_stereo(buffer: &GenericAudioBufferRef<'_>, out: &mut Vec<f32>) {
    let channels = buffer.spec().channels().count();
    let mut raw = Vec::new();
    buffer.copy_to_vec_interleaved::<f32>(&mut raw);
    fold(&raw, channels, out);
}

/// Any channel count to stereo. One and two channels keep their exact values.
fn fold(raw: &[f32], channels: usize, out: &mut Vec<f32>) {
    match channels {
        0 => {}
        1 => out.extend(raw.iter().flat_map(|&s| [s, s])),
        2 => out.extend_from_slice(raw),
        _ => {
            // Front pair at full level, centre and surrounds at -3 dB (ITU-R BS.775), the
            // low-frequency channel left out, then scaled so that the sum cannot clip.
            const SIDE: f32 = std::f32::consts::FRAC_1_SQRT_2;
            let surrounds = channels.saturating_sub(4).div_ceil(2) as f32;
            let scale = 1.0 / (1.0 + SIDE * (1.0 + surrounds));
            for frame in raw.chunks_exact(channels) {
                let (mut l, mut r) = (frame[0] + SIDE * frame[2], frame[1] + SIDE * frame[2]);
                for (i, s) in frame.iter().enumerate().skip(4) {
                    *(if i % 2 == 0 { &mut l } else { &mut r }) += SIDE * s;
                }
                out.extend([l * scale, r * scale]);
            }
        }
    }
}

fn codec_name(id: AudioCodecId) -> &'static str {
    match id {
        CODEC_ID_AAC => "AAC",
        CODEC_ID_ALAC => "ALAC",
        CODEC_ID_FLAC => "FLAC",
        CODEC_ID_MP3 => "MP3",
        CODEC_ID_OPUS => "Opus",
        CODEC_ID_VORBIS => "Vorbis",
        _ => "PCM",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Needs the test files of `melofy-lab media`; the folder is given in MELOFY_MEDIA.
    #[test]
    fn damage_inside_a_song_does_not_make_it_longer() {
        let Some(media) = std::env::var_os("MELOFY_MEDIA") else { return println!("skipped: no MELOFY_MEDIA") };
        for name in ["noise-inside.mp3", "noise-inside.flac"] {
            let file =
                crate::source::FileSource::open(&std::path::Path::new(&media).join("damaged").join(name)).unwrap();
            let source = Patient { inner: Box::new(file), budget: Duration::from_secs(5), cancel: Default::default() };
            let mut decoder = Decoder::open(source).unwrap();
            let mut out = Vec::new();
            let mut lost = 0;
            loop {
                match decoder.step(&mut out).unwrap() {
                    Step::End => break,
                    Step::Audio => {}
                    Step::Skipped | Step::Patched => lost += 1,
                }
            }
            let seconds = out.len() as f64 / 2.0 / f64::from(decoder.info().rate);
            println!("{name}: {seconds:.2} s of audio from a song of 6.01 s, {lost} marks of damage");
            assert!((5.0..=6.1).contains(&seconds) && lost > 0, "{name}: {seconds} s, {lost}");
        }
    }
}
