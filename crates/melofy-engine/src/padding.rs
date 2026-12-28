//! Encoder padding of AAC in MP4 files.
//!
//! The demuxer reads the edit list but does not apply it, so gapless AAC needs this small reader.
//! Two standards are understood:
//!
//! * the **edit list** (`edts/elst`, ISO/IEC 14496-12, 8.6.6): `media_time` is the number of leading
//!   samples to drop, `segment_duration` the length to play;
//! * the **iTunSMPB** comment: hexadecimal fields, of which the second is the delay, the third the
//!   padding and the fourth the number of real samples. It wins, because it counts samples, while an
//!   edit list counts in the coarser time units of the whole movie.

use std::io::{self, Read, Seek, SeekFrom};

/// Samples to drop at the start, and how many to play after that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Padding {
    pub delay: u64,
    pub frames: Option<u64>,
}

/// What the file states, before the sample rate is known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stated {
    Samples(Padding),
    /// Amounts with their units per second.
    Time {
        delay: (u64, u64),
        duration: (u64, u64),
    },
}

impl Stated {
    pub fn at_rate(self, rate: u32) -> Padding {
        let frames = |(t, scale): (u64, u64)| {
            ((u128::from(t) * u128::from(rate) + u128::from(scale) / 2) / u128::from(scale)) as u64
        };
        match self {
            Stated::Samples(p) => p,
            Stated::Time { delay, duration } => {
                Padding { delay: frames(delay), frames: Some(frames(duration)).filter(|&n| n > 0) }
            }
        }
    }
}

/// The movie header is held in memory. 16 MB is far above the size for hours of audio, and it
/// limits what a hostile file can demand.
const MAX_MOOV: u64 = 16 << 20;
/// An encoder delay above one second is not plausible and is treated as an unrelated edit.
const MAX_DELAY_SECONDS: u64 = 1;

/// Reads the padding of the first audio track. `None` for anything that is not an MP4 file or has
/// no padding data. Leaves the position of `src` undefined.
pub fn read_mp4<R: Read + Seek>(src: &mut R) -> io::Result<Option<Stated>> {
    let len = src.seek(SeekFrom::End(0))?;
    let mut at = 0u64;
    for _ in 0..64 {
        if at + 8 > len {
            return Ok(None);
        }
        src.seek(SeekFrom::Start(at))?;
        let mut head = [0u8; 16];
        src.read_exact(&mut head[..8])?;
        let mut size = u64::from(be32(&head, 0).unwrap_or(0));
        let kind: [u8; 4] = head[4..8].try_into().unwrap_or_default();
        let mut header = 8;
        if size == 1 {
            src.read_exact(&mut head[8..16])?;
            size = be64(&head, 8).unwrap_or(0);
            header = 16;
        } else if size == 0 {
            size = len - at;
        }
        if at == 0 && &kind != b"ftyp" {
            return Ok(None);
        }
        if size < header {
            return Ok(None);
        }
        if &kind == b"moov" {
            if size > MAX_MOOV {
                return Ok(None);
            }
            let mut moov = Vec::new();
            src.by_ref().take(size - header).read_to_end(&mut moov)?;
            return Ok(parse_moov(&moov));
        }
        at = at.saturating_add(size);
    }
    Ok(None)
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

fn be64(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(b.get(at..at.checked_add(8)?)?.try_into().ok()?))
}

/// Child boxes of `body` as `(type, content)`. Stops at the first impossible size.
fn boxes(body: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    let mut rest = body;
    std::iter::from_fn(move || {
        let size = be32(rest, 0)? as usize;
        let kind = rest.get(4..8)?.try_into().ok()?;
        let content = rest.get(8..size)?;
        rest = &rest[size..];
        Some((kind, content))
    })
}

fn child<'a>(body: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> {
    path.iter().try_fold(body, |b, want| boxes(b).find(|(k, _)| k == *want).map(|(_, c)| c))
}

/// Time units per second in a movie or media header: at 12 in version 0, at 20 in version 1.
fn timescale(header: &[u8]) -> Option<u64> {
    let at = if *header.first()? == 1 { 20 } else { 12 };
    be32(header, at).map(u64::from).filter(|&t| t > 0)
}

fn parse_moov(moov: &[u8]) -> Option<Stated> {
    if let Some(p) = itunes_comment(moov) {
        return Some(Stated::Samples(p));
    }
    let movie_scale = timescale(child(moov, &[b"mvhd"])?)?;
    let track = boxes(moov)
        .filter(|(k, _)| k == b"trak")
        .map(|(_, c)| c)
        .find(|t| child(t, &[b"mdia", b"hdlr"]).and_then(|h| h.get(8..12)) == Some(b"soun"))?;
    let media_scale = timescale(child(track, &[b"mdia", b"mdhd"])?)?;
    let elst = child(track, &[b"edts", b"elst"])?;
    let wide = *elst.first()? == 1;
    let entry = if wide { 20 } else { 12 };
    // Entries with media time -1 are empty edits, that is, silence before the track.
    let (duration, media_time) = (0..be32(elst, 4)?.min(16) as usize).find_map(|i| {
        let at = 8 + i * entry;
        let (d, m) = if wide {
            (be64(elst, at)?, be64(elst, at + 8)? as i64)
        } else {
            (be32(elst, at)?.into(), i64::from(be32(elst, at + 4)? as i32))
        };
        u64::try_from(m).ok().map(|m| (d, m))
    })?;
    if media_time > media_scale * MAX_DELAY_SECONDS {
        return None;
    }
    Some(Stated::Time { delay: (media_time, media_scale), duration: (duration, movie_scale) })
}

fn itunes_comment(moov: &[u8]) -> Option<Padding> {
    let meta = child(moov, &[b"udta", b"meta"])?;
    // `meta` starts with four bytes of version and flags.
    let items = child(meta.get(4..)?, &[b"ilst"])?;
    boxes(items)
        .filter(|(k, _)| k == b"----")
        .find(|(_, item)| child(item, &[b"name"]).and_then(|n| n.get(4..)) == Some(b"iTunSMPB"))
        .and_then(|(_, item)| {
            let text = std::str::from_utf8(child(item, &[b"data"])?.get(8..)?).ok()?;
            let mut fields = text.split_ascii_whitespace().skip(1);
            let mut next = || u64::from_str_radix(fields.next()?, 16).ok();
            let (delay, _padding, frames) = (next()?, next()?, next()?);
            (frames > 0 && delay < 192_000).then_some(Padding { delay, frames: Some(frames) })
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn bx(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut v = (body.len() as u32 + 8).to_be_bytes().to_vec();
        v.extend_from_slice(kind);
        v.extend_from_slice(body);
        v
    }

    fn header(scale: u32) -> Vec<u8> {
        let mut v = vec![0; 24];
        v[12..16].copy_from_slice(&scale.to_be_bytes());
        v
    }

    fn movie(media_time: i32, duration: u32) -> Vec<u8> {
        let mut elst = vec![0, 0, 0, 0, 0, 0, 0, 1];
        elst.extend(duration.to_be_bytes());
        elst.extend(media_time.to_be_bytes());
        elst.extend([0, 1, 0, 0]);
        let mut hdlr = vec![0; 8];
        hdlr.extend(b"soun");
        let mdia = [bx(b"mdhd", &header(44_100)), bx(b"hdlr", &hdlr)].concat();
        let trak = [bx(b"edts", &bx(b"elst", &elst)), bx(b"mdia", &mdia)].concat();
        let moov = [bx(b"mvhd", &header(1000)), bx(b"trak", &trak)].concat();
        [bx(b"ftyp", b"M4A "), bx(b"moov", &moov)].concat()
    }

    #[test]
    fn edit_list_gives_delay_and_length() {
        let p = read_mp4(&mut Cursor::new(movie(1024, 2000))).unwrap().unwrap();
        assert_eq!(p.at_rate(44_100), Padding { delay: 1024, frames: Some(88_200) });
    }

    #[test]
    fn negative_and_implausible_edits_are_ignored() {
        assert_eq!(read_mp4(&mut Cursor::new(movie(-1, 2000))).unwrap(), None);
        assert_eq!(read_mp4(&mut Cursor::new(movie(44_101, 2000))).unwrap(), None);
    }

    #[test]
    fn broken_files_never_panic() {
        let good = movie(1024, 2000);
        for i in 0..good.len() {
            let _ = read_mp4(&mut Cursor::new(&good[..i]));
            for v in [0, 1, 0x7f, 0xff] {
                let mut bad = good.clone();
                bad[i] = v;
                let _ = read_mp4(&mut Cursor::new(bad));
            }
        }
    }
}
