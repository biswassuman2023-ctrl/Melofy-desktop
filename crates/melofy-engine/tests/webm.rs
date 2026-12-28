//! Opus in WebM, the format that YouTube Music sends. The files are made here, from the packets of
//! the Ogg files of `melofy-lab media`, with the rounded time stamps that WebM has.

mod support;
use support::*;

use std::path::PathBuf;
use std::time::Duration;

use melofy_engine::*;

fn media(name: &str) -> Vec<u8> {
    let folder = std::env::var_os("MELOFY_MEDIA").expect("set MELOFY_MEDIA to the folder of `melofy-lab media`");
    std::fs::read(PathBuf::from(folder).join(name)).unwrap()
}

/// The packets of an Ogg file and the position that its last page states (RFC 3533).
fn packets(ogg: &[u8]) -> (Vec<Vec<u8>>, u64) {
    let (mut found, mut packet, mut end, mut at) = (Vec::new(), Vec::new(), 0, 0);
    while ogg.get(at..at + 4) == Some(b"OggS") {
        end = u64::from_le_bytes(ogg[at + 6..at + 14].try_into().unwrap());
        let count = usize::from(ogg[at + 26]);
        let mut body = at + 27 + count;
        for size in &ogg[at + 27..at + 27 + count] {
            packet.extend_from_slice(&ogg[body..body + usize::from(*size)]);
            body += usize::from(*size);
            if *size < 255 {
                found.push(std::mem::take(&mut packet));
            }
        }
        at = body;
    }
    (found, end)
}

/// An EBML element with a length of eight bytes (RFC 8794).
fn element(id: u32, content: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = id.to_be_bytes().into_iter().skip_while(|b| *b == 0).collect();
    out.extend((content.len() as u64 | 1 << 56).to_be_bytes());
    out.extend_from_slice(content);
    out
}

fn number(id: u32, value: u64) -> Vec<u8> {
    element(id, &value.to_be_bytes())
}

/// Clusters of ten seconds with an index in front, as YouTube writes them.
fn webm(ogg: &[u8]) -> Vec<u8> {
    let (packets, end) = packets(ogg);
    let head = &packets[0];
    let skip = u64::from(u16::from_le_bytes([head[10], head[11]]));
    let clusters: Vec<Vec<u8>> = packets[2..]
        .chunks(500)
        .enumerate()
        .map(|(n, chunk)| {
            let mut cluster = number(0xE7, n as u64 * 10_000);
            for (i, packet) in chunk.iter().enumerate() {
                let mut block = vec![0x81];
                block.extend((i as i16 * 20).to_be_bytes());
                block.push(0x80);
                block.extend_from_slice(packet);
                cluster.extend(element(0xA3, &block));
            }
            element(0x1F43_B675, &cluster)
        })
        .collect();
    let info = [
        number(0x2A_D7B1, 1_000_000),
        element(0x4D80, b"melofy"),
        element(0x5741, b"melofy"),
        element(0x4489, &((end - skip) as f64 / 48.0).ceil().to_be_bytes()),
    ]
    .concat();
    let sound = [element(0xB5, &48_000f64.to_be_bytes()), number(0x9F, u64::from(head[9]))].concat();
    let entry = [
        number(0xD7, 1),
        number(0x73C5, 1),
        number(0x83, 2),
        element(0x86, b"A_OPUS"),
        number(0x56AA, skip * 1_000_000_000 / 48_000),
        number(0x56BB, 80_000_000),
        element(0x63A2, head),
        element(0xE1, &sound),
    ]
    .concat();
    let front = [element(0x1549_A966, &info), element(0x1654_AE6B, &element(0xAE, &entry))].concat();
    let cues = |first: u64| {
        let mut at = first;
        let points: Vec<u8> = clusters
            .iter()
            .enumerate()
            .flat_map(|(n, cluster)| {
                let place = [number(0xF7, 1), number(0xF1, at)].concat();
                at += cluster.len() as u64;
                element(0xBB, &[number(0xB3, n as u64 * 10_000), element(0xB7, &place)].concat())
            })
            .collect();
        element(0x1C53_BB6B, &points)
    };
    let first = (front.len() + cues(0).len()) as u64;
    let segment = [front, cues(first), clusters.concat()].concat();
    let mut file = element(0x1A45_DFA3, &element(0x4282, b"webm"));
    file.extend(element(0x1853_8067, &segment));
    file
}

fn play(rate: u32, files: &[Vec<u8>]) -> (Vec<f32>, Vec<Event>) {
    let b = Bench::new(rate);
    b.start(track(0, &files[0].clone().into()));
    for (i, file) in files.iter().enumerate().skip(1) {
        b.prepare(track(i as u64, &file.clone().into()));
    }
    (b.pull_to_end(), b.all_events())
}

#[test]
fn sounds_like_the_ogg_file_with_the_same_packets() {
    for name in ["opus48-whole.opus", "opus48-mono-whole.opus"] {
        let ogg = media(name);
        let (reference, _) = play(48_000, std::slice::from_ref(&ogg));
        let (out, events) = play(48_000, &[webm(&ogg)]);
        let same = reference.len().min(out.len()) - 48_000 / 10;
        assert!(same > 48_000 * 2);
        assert_eq!(largest_difference(&out[..same], &reference[..same]), 0.0, "{name}");
        assert!(!events.iter().any(|e| matches!(e, Event::Warning { .. })), "{name}: {events:?}");
        let started = events.iter().find_map(|e| match e {
            Event::Started { length, codec, .. } => Some((*codec, length.unwrap().as_millis())),
            _ => None,
        });
        let (codec, length) = started.unwrap();
        println!("{name}: {codec}, {length} ms");
        assert_eq!(codec, "Opus");
    }
}

/// WebM states its length in milliseconds, so up to one of them may lie between two songs.
#[test]
fn songs_join_within_a_millisecond() {
    let (a, b) = (media("opus48-a.opus"), media("opus48-b.opus"));
    let (reference, _) = play(48_000, &[a.clone(), b.clone()]);
    let (out, _) = play(48_000, &[webm(&a), webm(&b)]);
    let cut = 131_071 * 2;
    let piece = &reference[cut + 20_000..cut + 21_000];
    let shift = find_near(&out, piece, cut + 20_000, 200).expect("the second song");
    println!("the second song begins {shift} frames later");
    assert!((0..48).contains(&shift));
}

fn find_near(out: &[f32], piece: &[f32], at: usize, reach: usize) -> Option<i64> {
    (0..=2 * reach).find_map(|n| {
        let from = at + n * 2 - reach * 2;
        (largest_difference(out.get(from..from + piece.len())?, piece) == 0.0).then_some(n as i64 - reach as i64)
    })
}

#[test]
fn seeking_is_exact() {
    let ogg = media("opus48-whole.opus");
    let (whole, _) = play(48_000, std::slice::from_ref(&ogg));
    let b = Bench::new(48_000);
    b.start(track(1, &webm(&ogg).into()));
    b.pull(1_000);
    for ms in [2_345u64, 0, 4_007, 1_511, 3_000] {
        b.engine.seek(Duration::from_millis(ms));
        b.engine.sync();
        let out = b.pull(4_800);
        // The old place fades out in the first 5 ms. After its run-up Opus agrees to a few percent, in Ogg
        // files as well.
        let piece = &out[4_000..4_800];
        let target = ms as usize * 48 * 2 + 4_000;
        let (shift, error) = (0..=600)
            .map(|n| (n as i64 - 300, target + n * 2))
            .filter(|(shift, _)| target as i64 + shift * 2 >= 0)
            .filter_map(|(shift, _)| {
                let from = (target as i64 + shift * 2) as usize;
                Some((shift, largest_difference(whole.get(from..from + piece.len())?, piece)))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        println!("{ms} ms: {shift} frames, difference {error}");
        assert!((-242..=0).contains(&shift) && error < 0.05, "{ms} ms: {shift} frames, difference {error}");
    }
}

#[test]
fn a_file_that_breaks_off_ends_the_song() {
    let whole = webm(&media("opus48-whole.opus"));
    let good = noise(3, 5_000);
    for part in [40, whole.len() / 3, whole.len() / 2 + 7] {
        let b = Bench::new(48_000);
        b.start(track(1, &whole[..part].to_vec().into()));
        b.pull_to_end();
        b.engine.load(track(2, &wav(48_000, &good)), Duration::ZERO);
        b.engine.sync();
        let out = b.pull(6_000);
        assert!(find(&out, &floats(&good)[4_000..4_400]).is_some(), "{part} bytes: the next song does not play");
    }
}
