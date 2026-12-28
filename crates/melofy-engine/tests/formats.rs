//! Every format, with the files that `melofy-lab media` makes. The folder comes from
//! `MELOFY_MEDIA`. Without it these tests fail with a message instead of passing silently.

mod support;
use support::*;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use melofy_engine::*;

fn media(name: &str) -> PathBuf {
    let folder = std::env::var_os("MELOFY_MEDIA").expect("set MELOFY_MEDIA to the folder of `melofy-lab media`");
    let path = PathBuf::from(folder).join(name);
    assert!(path.exists(), "missing test file {}", path.display());
    path
}

fn reference(case: &str) -> Vec<f32> {
    let bytes = std::fs::read(media(&format!("{case}-whole.f32"))).unwrap();
    bytes.chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect()
}

fn play(rate: u32, files: &[String]) -> (Vec<f32>, Vec<Event>) {
    let b = Bench::new(rate);
    b.start(Track::file(0, media(&files[0])));
    for (i, f) in files.iter().enumerate().skip(1) {
        b.prepare(Track::file(i as u64, media(f)));
    }
    let mut out = Vec::new();
    while !b.saw(|e| *e == Event::Ended) {
        out.extend(b.pull(441));
        assert!(out.len() < 20_000_000);
    }
    (out, b.all_events())
}

/// Frames of the song according to the engine's own clock, so that silence after the end does not
/// count: the output length is known to 441 frames, the rest is compared as signal.
fn length_of(rate: u32, file: &str) -> u64 {
    let b = Bench::new(rate);
    b.start(Track::file(0, media(file)));
    let marker = noise(7, 5_000);
    b.prepare(track(1, &wav(rate, &marker)));
    let out = b.pull_to_end();
    find(&out, &floats(&marker)[..200]).expect("the marker behind the song") as u64
}

fn rms(x: impl Iterator<Item = f32>) -> f64 {
    let (n, sum) = x.fold((0u64, 0.0f64), |(n, s), v| (n + 1, s + f64::from(v) * f64::from(v)));
    (sum / n.max(1) as f64).sqrt()
}

/// Shift in frames at which `a` fits `b` best, searched up to 3,000 frames in both directions.
fn best_shift(a: &[f32], b: &[f32]) -> i64 {
    let window = 40_000.min(a.len() / 2).min(b.len() / 2).saturating_sub(6_000);
    let score = |shift: i64| -> f64 {
        (3_000..3_000 + window)
            .step_by(3)
            .map(|i| f64::from(a[i * 2]) * f64::from(b[(i as i64 + shift) as usize * 2]))
            .sum()
    };
    (-3_000..=3_000).max_by(|&x, &y| score(x).total_cmp(&score(y))).unwrap_or(0)
}

#[derive(Clone, Copy)]
enum Kind {
    Exact,
    Lossy,
}

fn check(case: &str, ext: &str, rate: u32, kind: Kind) {
    let pcm = reference(case);
    let name = |part: &str| format!("{case}-{part}.{ext}");
    let cut = 131_071u64;
    let total = (pcm.len() / 2) as u64;
    let lengths = [("whole", total), ("a", cut), ("b", total - cut)];
    let found: Vec<(u64, u64)> = lengths.iter().map(|(p, n)| (length_of(rate, &name(p)), *n)).collect();
    let (whole, events) = play(rate, &[name("whole")]);
    let (joined, _) = play(rate, &[name("a"), name("b")]);
    let codec = events.iter().find_map(|e| if let Event::Started { codec, .. } = e { Some(*codec) } else { None });
    let n = pcm.len();
    assert!(!events.iter().any(|e| matches!(e, Event::Warning { .. })), "a good file caused a warning");
    match kind {
        Kind::Exact => {
            println!(
                "{case}: {codec:?}, frames found/expected {found:?}, whole exact {}, cut exact {}",
                whole[..n] == pcm,
                joined[..n] == pcm
            );
            assert!(whole[..n] == pcm && joined[..n] == pcm);
        }
        Kind::Lossy => {
            let shift = best_shift(&whole, &pcm);
            let noise = rms(whole[..n].iter().zip(&pcm).map(|(a, b)| a - b));
            let signal = rms(pcm.iter().copied());
            // The join is judged against the error that the codec makes everywhere: the largest
            // error in 20 ms around it, relative to the largest error in the whole uncut song.
            let at = cut as usize * 2;
            let around = |v: &[f32]| largest_difference(&v[at - 1920..at + 1920], &pcm[at - 1920..at + 1920]);
            let steps = |v: &[f32]| v.windows(3).step_by(2).map(|w| (w[2] - w[0]).abs()).fold(0.0, f32::max);
            let everywhere = largest_difference(&whole[..n], &pcm);
            println!(
                "{case}: {codec:?}, frames found/expected {found:?}, shift {shift}, codec noise {:.1} dB, largest error at the join {:.4} (uncut there {:.4}, uncut anywhere {everywhere:.4}), largest step at the join {:.4} (uncut anywhere {:.4})",
                20.0 * (noise / signal).log10(),
                around(&joined),
                around(&whole),
                steps(&joined[at - 1920..at + 1920]),
                steps(&whole[..n]),
            );
            assert_eq!(shift, 0, "delay not removed");
            assert!(steps(&joined[at - 1920..at + 1920]) <= steps(&whole[..n]) * 1.5, "click at the join");
        }
    }
    for (got, want) in found {
        assert_eq!(got, want, "wrong number of samples");
    }
}

macro_rules! cases { ($($test:ident: $case:literal . $ext:literal, $rate:literal, $kind:ident;)*) => {
    $(#[test] fn $test() { check($case, $ext, $rate, Kind::$kind); })*
} }

cases! {
    join_wav_44_16: "wav44-16"."wav", 44_100, Exact;
    join_wav_48_24: "wav48-24"."wav", 48_000, Exact;
    join_wav_96_24: "wav96-24"."wav", 96_000, Exact;
    join_wav_mono: "wav44-16-mono"."wav", 44_100, Exact;
    join_flac_44_16: "flac44-16"."flac", 44_100, Exact;
    join_flac_48_24: "flac48-24"."flac", 48_000, Exact;
    join_flac_96_24: "flac96-24"."flac", 96_000, Exact;
    join_flac_mono: "flac48-16-mono"."flac", 48_000, Exact;
    join_mp3_44_cbr: "mp3-44-cbr"."mp3", 44_100, Lossy;
    join_mp3_48_vbr: "mp3-48-vbr"."mp3", 48_000, Lossy;
    join_mp3_mono: "mp3-44-mono"."mp3", 44_100, Lossy;
    join_vorbis_44: "vorbis44"."ogg", 44_100, Lossy;
    join_vorbis_mono: "vorbis48-mono"."ogg", 48_000, Lossy;
    join_opus: "opus48"."opus", 48_000, Lossy;
    join_opus_mono: "opus48-mono"."opus", 48_000, Lossy;
}

// The padding of these files was written by our own tool, because no encoder at hand states it.
cases! {
    join_aac_edit_list: "aac44-tagged-elst"."m4a", 44_100, Lossy;
    join_aac_itunsmpb: "aac44-tagged-smpb"."m4a", 44_100, Lossy;
    join_alac_44_16: "alac44-16-tagged-elst"."m4a", 44_100, Exact;
    join_alac_48_24: "alac48-24-tagged-elst"."m4a", 48_000, Exact;
    join_alac_96_24: "alac96-24-tagged-elst"."m4a", 96_000, Exact;
}

/// The Windows encoder fills the last packet with silence and does not say how much. Nobody can
/// remove that exactly, so these files play whole packets.
fn unstated(case: &str, rate: u32, packet: u64, exact: bool) {
    let pcm = reference(case);
    let name = format!("{case}-whole.m4a");
    let frames = length_of(rate, &name);
    let music = (pcm.len() / 2) as u64;
    let (whole, events) = play(rate, &[name]);
    assert_eq!(best_shift(&whole, &pcm), 0);
    let gap = (frames - music) as f64 * 1000.0 / f64::from(rate);
    println!(
        "{case}: padding not stated, {music} frames of music, {frames} played, {gap:.1} ms of silence at the end, samples exact {}",
        whole[..pcm.len()] == pcm
    );
    assert_eq!(frames, music.next_multiple_of(packet));
    assert!(!exact || whole[..pcm.len()] == pcm);
    assert!(!events.iter().any(|e| matches!(e, Event::Warning { .. })));
}

#[test]
fn unstated_aac_44() {
    unstated("aac44", 44_100, 1024, false);
}
#[test]
fn unstated_aac_48() {
    unstated("aac48", 48_000, 1024, false);
}
#[test]
fn unstated_alac_44_16() {
    unstated("alac44-16", 44_100, 4096, true);
}
#[test]
fn unstated_alac_48_24() {
    unstated("alac48-24", 48_000, 4096, true);
}
#[test]
fn unstated_alac_96_24() {
    unstated("alac96-24", 96_000, 4096, true);
}

/// Damaged files. None may hang or crash the player, and a good song must play afterwards.
#[test]
fn damaged_files() {
    let mut names: Vec<_> = std::fs::read_dir(media("damaged")).unwrap().map(|f| f.unwrap().path()).collect();
    names.sort();
    assert!(names.len() >= 15);
    for path in names {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let b = Bench::new(44_100);
        b.start(Track::file(1, path));
        let mut frames = 0usize;
        while !b.saw(|e| *e == Event::Ended) {
            frames += b.pull(4_410).len() / 2;
            assert!(frames < 3_000_000, "{name} never ends");
        }
        let events: Vec<String> = b
            .all_events()
            .iter()
            .filter_map(|e| match e {
                Event::Started { codec, length, .. } => Some(format!("plays as {codec}, stated length {length:?}")),
                Event::Failed { reason, .. } => Some(format!("refused: {reason:?}")),
                Event::Warning { warning, .. } => Some(format!("warning: {warning:?}")),
                _ => None,
            })
            .collect();
        println!("damaged/{name}: {}", events.join("; "));
        assert!(!events.is_empty(), "{name}: silent failure");
        let good = noise(3, 5_000);
        b.engine.load(track(2, &wav(44_100, &good)), Duration::ZERO);
        b.engine.sync();
        let out = b.pull(6_000);
        assert!(find(&out, &floats(&good)[4_000..4_400]).is_some(), "{name}: the next song does not play");
    }
}

/// Seeks to ten places and compares with the same file played through.
fn seek_error(file: &str, rate: u32) {
    let (whole, _) = play(rate, &[file.to_string()]);
    let frames = length_of(rate, file) as usize;
    let b = Bench::new(rate);
    b.start(Track::file(1, media(file)));
    b.pull(1_000);
    let mut worst_error = 0i64;
    let mut worst_level = 0.0f32;
    let mut worst_time = Duration::ZERO;
    for i in 0..10usize {
        let target = (i * 7 % 10) * frames / 11 + 137 * i;
        let to = Duration::from_secs_f64(target as f64 / f64::from(rate));
        let begin = Instant::now();
        b.engine.seek(to);
        b.engine.sync();
        let out = b.pull(rate as usize / 20);
        worst_time = worst_time.max(begin.elapsed());
        let piece = &out[1_000 * 2..1_400 * 2];
        // At most 5 ms of the old place fade out first.
        let near = (target.saturating_sub(3_000)..target + 3_000)
            .filter(|&at| at * 2 + piece.len() <= whole.len())
            .map(|at| (at, largest_difference(piece, &whole[at * 2..at * 2 + piece.len()])))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        let fade = 1_000 - (near.0 as i64 - target as i64);
        let error = if (0..=rate as i64 / 200 + 2).contains(&fade) { 0 } else { fade };
        worst_error = if error.abs() > worst_error.abs() { error } else { worst_error };
        worst_level = worst_level.max(near.1);
    }
    println!(
        "seek {file}: position error {worst_error} frames, largest difference to playing through {worst_level:e}, longest time to 50 ms of audio {worst_time:?}"
    );
    assert_eq!(worst_error, 0);
}

macro_rules! seeks { ($($test:ident: $file:literal, $rate:literal;)*) => {
    $(#[test] fn $test() { seek_error($file, $rate); })*
} }

seeks! {
    seek_wav: "wav48-24-whole.wav", 48_000;
    seek_flac: "flac44-16-whole.flac", 44_100;
    seek_flac_96: "flac96-24-whole.flac", 96_000;
    seek_mp3_cbr: "mp3-44-cbr-whole.mp3", 44_100;
    seek_mp3_vbr: "mp3-48-vbr-whole.mp3", 48_000;
    seek_vorbis: "vorbis44-whole.ogg", 44_100;
    seek_opus: "opus48-whole.opus", 48_000;
    seek_aac: "aac44-whole.m4a", 44_100;
    seek_alac: "alac48-24-whole.m4a", 48_000;
}
