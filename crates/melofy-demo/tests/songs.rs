//! Writes the real files and looks at the sound. Nothing is played.
//!
//! `cargo test --release -p melofy-demo --test songs -- --ignored --nocapture`

use std::path::Path;
use std::time::{Duration, Instant};

use melofy_api::{Library, SongId, Sort};
use melofy_demo::DemoLibrary;

const RATE: usize = 44_100;

fn read(path: &Path) -> Vec<[f32; 2]> {
    let bytes = std::fs::read(path).unwrap();
    assert_eq!((&bytes[..4], &bytes[8..16], &bytes[36..40]), (&b"RIFF"[..], &b"WAVEfmt "[..], &b"data"[..]));
    let size = u32::from_le_bytes(bytes[40..44].try_into().unwrap()) as usize;
    assert_eq!(
        (size + 44, size + 8 + 36 - 8),
        (bytes.len(), u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize)
    );
    let sample = |b: &[u8]| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32_768.0;
    bytes[44..].chunks_exact(4).map(|f| [sample(f), sample(&f[2..])]).collect()
}

fn decibels(x: f32) -> f32 {
    20.0 * x.max(1e-6).log10()
}

fn rms(frames: &[[f32; 2]]) -> f32 {
    (frames.iter().flatten().map(|s| s * s).sum::<f32>() / (frames.len() * 2) as f32).sqrt()
}

/// Strength of one frequency (Goertzel's method).
fn tone(frames: &[[f32; 2]], hertz: f32) -> f32 {
    let c = 2.0 * (std::f32::consts::TAU * hertz / RATE as f32).cos();
    let (mut a, mut b) = (0.0f32, 0.0f32);
    for f in frames {
        (a, b) = (f[0] + f[1] + c * a - b, a);
    }
    (a * a + b * b - c * a * b).max(0.0).sqrt() / frames.len() as f32
}

#[test]
#[ignore = "writes 146 MB; run in release"]
fn songs_are_complete_and_gentle() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("songs");
    let _ = std::fs::remove_dir_all(&folder);
    let library = DemoLibrary::new(Some(&folder));
    assert!(!library.song(SongId(9)).unwrap().playable);

    let start = Instant::now();
    let files = melofy_demo::write_songs(&folder).unwrap();
    println!("made in {:.1} s", start.elapsed().as_secs_f32());
    assert!(start.elapsed() < Duration::from_secs(20));
    let start = Instant::now();
    assert_eq!(melofy_demo::write_songs(&folder).unwrap(), files);
    assert!(start.elapsed() < Duration::from_millis(500), "complete files are kept");

    let playable: Vec<SongId> =
        library.songs("", Sort::RecentlyAdded).iter().copied().filter(|s| library.file(*s).is_some()).collect();
    assert_eq!(playable, [0, 1, 2, 8, 9, 10, 11, 12].map(SongId));
    let mut sounds = Vec::new();
    for id in &playable {
        let (song, frames) = (library.song(*id).unwrap(), read(&library.file(*id).unwrap()));
        assert!(song.playable);
        assert_eq!(song.length, Duration::from_secs((frames.len() / RATE) as u64));
        assert_eq!(frames.len() % RATE, 0);
        let peak = frames.iter().flatten().fold(0.0f32, |p, s| p.max(s.abs()));
        let steepest = frames.windows(2).map(|w| (w[1][0] - w[0][0]).abs()).fold(0.0, f32::max);
        let offset = frames.iter().map(|f| f[0]).sum::<f32>() / frames.len() as f32;
        println!(
            "{:<24} {:3} s  peak {:6.1} dB  mean {:6.1} dB  steepest step {:.3}  offset {offset:.5}",
            song.title,
            song.length.as_secs(),
            decibels(peak),
            decibels(rms(&frames)),
            steepest
        );
        let parts: Vec<String> =
            frames.chunks(frames.len() / 12 + 1).map(|c| format!("{:.0}", decibels(rms(c)))).collect();
        println!("    loudness in twelfths: {}", parts.join(" "));
        assert!((0.15..0.93).contains(&peak) && steepest < 0.25 && offset.abs() < 0.002);
        sounds.push(frames);
    }

    // The border between the first two songs of the album sounds on without a jump.
    let (before, after) = (&sounds[3], &sounds[4]);
    let jump = (after[0][0] - before[before.len() - 1][0]).abs();
    let near: Vec<_> = before[before.len() - RATE..].iter().chain(&after[..RATE]).copied().collect();
    let usual = near.windows(2).map(|w| (w[1][0] - w[0][0]).abs()).fold(0.0, f32::max);
    let (end, start) = (rms(&before[before.len() - RATE / 4..]), rms(&after[..RATE / 4]));
    println!(
        "border: step {jump:.4}, largest step nearby {usual:.4}, level {:.1} and {:.1} dB",
        decibels(end),
        decibels(start)
    );
    assert!(jump <= usual && end > 0.01 && (decibels(end) - decibels(start)).abs() < 6.0);

    // "hums" is an A of 440 Hz from 78.91 s; "what" an F sharp of 370 Hz from 80.43 s.
    let part = |from: f64, to: f64| &after[(from * RATE as f64) as usize..(to * RATE as f64) as usize];
    let (rest, hums, what) = (part(79.98, 80.38), part(79.1, 79.5), part(80.5, 80.8));
    println!(
        "440 Hz: hums {:.4}, pause {:.4}; 370 Hz: pause {:.4}, what {:.4}",
        tone(hums, 440.0),
        tone(rest, 440.0),
        tone(rest, 370.0),
        tone(what, 370.0)
    );
    assert!(tone(hums, 440.0) > 2.0 * tone(rest, 440.0));
    let _ = std::fs::remove_dir_all(&folder);
}
