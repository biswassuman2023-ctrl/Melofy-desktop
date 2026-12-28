//! Reads and adds the padding data of an M4A file with one audio track.
//!
//! Boxes: ISO/IEC 14496-12. `iTunSMPB` is the comment iTunes writes; its layout is public
//! knowledge: 12 hexadecimal numbers, of which the second is the delay, the third the padding and
//! the fourth the number of frames.

use crate::Res;

/// A box in the file: where it starts, where its content starts, where it ends.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Span {
    start: usize,
    body: usize,
    end: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Padding {
    pub delay: u32,
    pub frames: u64,
}

fn word(file: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(file.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

fn long(file: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(file.get(at..at.checked_add(8)?)?.try_into().ok()?))
}

/// The first box called `name` in `from..to`.
fn child(file: &[u8], from: usize, to: usize, name: &[u8]) -> Option<Span> {
    let mut start = from;
    while start + 8 <= to {
        let (size, head) = match word(file, start)? {
            1 => (usize::try_from(long(file, start + 8)?).ok()?, 16),
            0 => (to - start, 8), // reaches to the end
            n => (n as usize, 8),
        };
        let end = start.checked_add(size).filter(|&end| size >= head && end <= to)?;
        if &file[start + 4..start + 8] == name {
            // `meta` has four bytes of version and flags before its children.
            return Some(Span { start, body: start + head + if name == b"meta" { 4 } else { 0 }, end });
        }
        start = end;
    }
    None
}

/// All boxes along `path`, outermost first.
fn walk(file: &[u8], path: &[&[u8; 4]]) -> Option<Vec<Span>> {
    let mut found: Vec<Span> = Vec::new();
    for name in path {
        let (from, to) = found.last().map_or((0, file.len()), |s| (s.body, s.end));
        found.push(child(file, from, to, *name)?);
    }
    Some(found)
}

fn find(file: &[u8], path: &[&[u8; 4]]) -> Option<Span> {
    walk(file, path)?.pop()
}

fn need(file: &[u8], path: &[&[u8; 4]]) -> Res<Span> {
    find(file, path).ok_or_else(|| {
        let names: Vec<_> = path.iter().map(|n| String::from_utf8_lossy(*n)).collect();
        format!("no box {} in the M4A", names.join("/")).into()
    })
}

const STBL: [&[u8; 4]; 5] = [b"moov", b"trak", b"mdia", b"minf", b"stbl"];

fn table(name: &'static [u8; 4]) -> [&'static [u8; 4]; 6] {
    [STBL[0], STBL[1], STBL[2], STBL[3], STBL[4], name]
}

/// Frames in all packets as the time table counts them.
pub fn coded_frames(file: &[u8]) -> Option<u64> {
    let stts = find(file, &table(b"stts"))?;
    let rows = word(file, stts.body + 4)? as usize;
    let mut sum = 0u64;
    for row in 0..rows {
        let at = stts.body + 8 + row * 8;
        sum = sum.checked_add(u64::from(word(file, at)?) * u64::from(word(file, at + 4)?))?;
    }
    Some(sum)
}

/// The first entry of the edit list, if any.
pub fn edit_list(file: &[u8]) -> Option<Padding> {
    let elst = find(file, &[b"moov", b"trak", b"edts", b"elst"])?;
    if file.get(elst.body)? != &0 || word(file, elst.body + 4)? == 0 {
        return None;
    }
    Some(Padding { frames: u64::from(word(file, elst.body + 8)?), delay: word(file, elst.body + 12)? })
}

pub fn itunsmpb(file: &[u8]) -> Option<Padding> {
    let ilst = find(file, &[b"moov", b"udta", b"meta", b"ilst"])?;
    let mut from = ilst.body;
    while let Some(item) = child(file, from, ilst.end, b"----") {
        let name = child(file, item.body, item.end, b"name")?;
        if file.get(name.body + 4..name.end)? == b"iTunSMPB" {
            let data = child(file, item.body, item.end, b"data")?;
            let text = std::str::from_utf8(file.get(data.body + 8..data.end)?).ok()?;
            let numbers: Vec<u64> = text.split_whitespace().map_while(|n| u64::from_str_radix(n, 16).ok()).collect();
            return Some(Padding { delay: u32::try_from(*numbers.get(1)?).ok()?, frames: *numbers.get(3)? });
        }
        from = item.end;
    }
    None
}

fn boxed(name: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = (body.len() as u32 + 8).to_be_bytes().to_vec();
    out.extend_from_slice(name);
    out.extend_from_slice(body);
    out
}

/// Adds `by` to every chunk offset that points to `from` or behind it.
fn shift_chunks(file: &mut [u8], from: usize, by: usize) -> Res<()> {
    if let Some(stco) = find(file, &table(b"stco")) {
        for i in 0..word(file, stco.body + 4).ok_or("short stco")? as usize {
            let at = stco.body + 8 + i * 4;
            let offset = word(file, at).ok_or("short stco")?;
            if offset as usize >= from {
                let moved = offset.checked_add(u32::try_from(by)?).ok_or("chunk offset too large for stco")?;
                file[at..at + 4].copy_from_slice(&moved.to_be_bytes());
            }
        }
    }
    if let Some(co64) = find(file, &table(b"co64")) {
        for i in 0..word(file, co64.body + 4).ok_or("short co64")? as usize {
            let at = co64.body + 8 + i * 8;
            let offset = long(file, at).ok_or("short co64")?;
            if offset >= from as u64 {
                file[at..at + 8].copy_from_slice(&(offset + by as u64).to_be_bytes());
            }
        }
    }
    Ok(())
}

/// Puts `new` at `at`, inside the boxes of `path`: makes them larger and corrects the chunk offsets.
fn insert(file: &[u8], path: &[&[u8; 4]], at: usize, new: &[u8]) -> Res<Vec<u8>> {
    let mut out = file.to_vec();
    // The offsets are changed first, while the box tree is still whole.
    shift_chunks(&mut out, at, new.len())?;
    for span in walk(file, path).ok_or("the box to extend is missing")? {
        match word(file, span.start) {
            Some(0) => {}
            Some(1) => {
                let size = (span.end - span.start + new.len()) as u64;
                out[span.start + 8..span.start + 16].copy_from_slice(&size.to_be_bytes());
            }
            _ => {
                let size = u32::try_from(span.end - span.start + new.len())?;
                out[span.start..span.start + 4].copy_from_slice(&size.to_be_bytes());
            }
        }
    }
    out.splice(at..at, new.iter().copied());
    Ok(out)
}

/// Adds an edit list that plays `frames` frames after skipping `delay`.
pub fn with_edit_list(file: &[u8], delay: u32, frames: u32) -> Res<Vec<u8>> {
    if edit_list(file).is_some() {
        return Err("the file already has an edit list".into());
    }
    let (movie, track) = (need(file, &[b"moov", b"mvhd"])?, need(file, &[b"moov", b"trak", b"tkhd"])?);
    let media = need(file, &[b"moov", b"trak", b"mdia", b"mdhd"])?;
    if [movie, track, media].iter().any(|s| file[s.body] != 0) {
        return Err("only version 0 headers are supported".into());
    }
    // The length of an edit counts in the movie's time scale. Windows sets it to the sample rate;
    // with any other scale the length could not be exact.
    if word(file, movie.body + 12) != word(file, media.body + 12) {
        return Err("the time scales of movie and track differ".into());
    }
    let mut out = file.to_vec();
    // ISO 14496-12: with edits, the track's length is their sum, and the movie's that of its longest track.
    out[movie.body + 16..movie.body + 20].copy_from_slice(&frames.to_be_bytes());
    out[track.body + 20..track.body + 24].copy_from_slice(&frames.to_be_bytes());
    let mut list = vec![0; 4]; // version 0
    for n in [1, frames, delay, 0x0001_0000] {
        list.extend_from_slice(&n.to_be_bytes()); // one entry: length, start, speed 1.0
    }
    insert(&out, &[b"moov", b"trak"], track.end, &boxed(b"edts", &boxed(b"elst", &list)))
}

pub fn with_itunsmpb(file: &[u8], delay: u32, padding: u32, frames: u64) -> Res<Vec<u8>> {
    if itunsmpb(file).is_some() {
        return Err("the file already has an iTunSMPB comment".into());
    }
    let text = format!(" 00000000 {delay:08X} {padding:08X} {frames:016X}{}", " 00000000".repeat(8));
    let flagged = |flags: u32, rest: &[u8]| [&flags.to_be_bytes(), rest].concat();
    let item = [
        boxed(b"mean", &flagged(0, b"com.apple.iTunes")),
        boxed(b"name", &flagged(0, b"iTunSMPB")),
        // Type 1 is UTF-8 text; then four bytes of locale.
        boxed(b"data", &flagged(1, &[&[0; 4], text.as_bytes()].concat())),
    ]
    .concat();
    let path: [&[u8; 4]; 4] = [b"moov", b"udta", b"meta", b"ilst"];
    let list = need(file, &path)?;
    insert(file, &path, list.end, &boxed(b"----", &item))
}

/// Moves `moov` before `mdat`, as files made for streaming have it.
pub fn with_moov_first(file: &[u8]) -> Res<Vec<u8>> {
    let (moov, mdat) = (need(file, &[b"moov"])?, need(file, &[b"mdat"])?);
    if moov.start < mdat.start {
        return Ok(file.to_vec());
    }
    let mut out = file.to_vec();
    shift_chunks(&mut out, mdat.start, moov.end - moov.start)?;
    let header: Vec<u8> = out.drain(moov.start..moov.end).collect();
    out.splice(mdat.start..mdat.start, header);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const AUDIO: &[u8] = b"the packets";

    fn version0(rest: &[u32]) -> Vec<u8> {
        [0].iter().chain(rest).flat_map(|n| n.to_be_bytes()).collect()
    }

    /// The smallest M4A our functions need: one chunk that holds `AUDIO`.
    fn sample(long_offsets: bool) -> Vec<u8> {
        let ftyp = boxed(b"ftyp", b"M4A \0\0\0\0");
        let at = ftyp.len() as u32 + 8;
        let chunks =
            if long_offsets { boxed(b"co64", &version0(&[1, 0, at])) } else { boxed(b"stco", &version0(&[1, at])) };
        let stbl = boxed(b"stbl", &[boxed(b"stts", &version0(&[2, 3, 1024, 1, 500])), chunks].concat());
        let mdhd = boxed(b"mdhd", &version0(&[0, 0, 44_100, 3572, 0]));
        let mdia = boxed(b"mdia", &[mdhd, boxed(b"minf", &stbl)].concat());
        let tkhd = boxed(b"tkhd", &version0(&[0, 0, 1, 0, 3572, 0]));
        let trak = boxed(b"trak", &[tkhd, mdia].concat());
        let udta = boxed(b"udta", &boxed(b"meta", &[vec![0; 4], boxed(b"ilst", &[])].concat()));
        let mvhd = boxed(b"mvhd", &version0(&[0, 0, 44_100, 3572]));
        [ftyp, boxed(b"mdat", AUDIO), boxed(b"moov", &[mvhd, trak, udta].concat())].concat()
    }

    fn moov_is_first(file: &[u8]) -> bool {
        find(file, &[b"moov"]).unwrap().start < find(file, &[b"mdat"]).unwrap().start
    }

    /// Follows the chunk offset, as a player does.
    fn audio(file: &[u8]) -> &[u8] {
        let at = match find(file, &table(b"stco")) {
            Some(s) => word(file, s.body + 8).unwrap() as usize,
            None => long(file, find(file, &table(b"co64")).unwrap().body + 8).unwrap() as usize,
        };
        &file[at..at + AUDIO.len()]
    }

    #[test]
    fn padding_data_goes_in_and_comes_out_with_moov_last_and_first() {
        for long_offsets in [false, true] {
            let last = sample(long_offsets);
            let first = with_moov_first(&last).unwrap();
            assert!(!moov_is_first(&last) && moov_is_first(&first));
            for file in [last, first] {
                assert_eq!(audio(&file), AUDIO);
                assert_eq!(coded_frames(&file), Some(3572));
                assert_eq!((edit_list(&file), itunsmpb(&file)), (None, None));
                let edited = with_edit_list(&file, 1024, 2000).unwrap();
                assert_eq!(edit_list(&edited), Some(Padding { delay: 1024, frames: 2000 }));
                assert_eq!(audio(&edited), AUDIO);
                let both = with_itunsmpb(&edited, 1024, 548, 2000).unwrap();
                assert_eq!(itunsmpb(&both), Some(Padding { delay: 1024, frames: 2000 }));
                assert_eq!(edit_list(&both), Some(Padding { delay: 1024, frames: 2000 }));
                assert_eq!(audio(&both), AUDIO);
                assert!(with_edit_list(&both, 1, 1).is_err() && with_itunsmpb(&both, 1, 1, 1).is_err());
            }
        }
    }

    #[test]
    fn cut_off_files_are_refused_without_a_panic() {
        let file = sample(false);
        for length in 0..file.len() {
            assert!(with_edit_list(&file[..length], 1, 1).is_err());
            assert!(with_itunsmpb(&file[..length], 1, 1, 1).is_err());
            let _ = (coded_frames(&file[..length]), itunsmpb(&file[..length]));
        }
    }
}
