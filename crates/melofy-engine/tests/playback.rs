//! Joins, seeking and queue changes, rendered into memory. No sound card is involved.

mod support;
use support::*;

use std::sync::Arc;
use std::time::{Duration, Instant};

use melofy_engine::*;

const RATE: u32 = 48_000;
const CUT: usize = 70_001;

#[test]
fn a_cut_signal_plays_like_the_whole_one() {
    let signal = noise(1, 150_000);
    let b = Bench::new(RATE);
    b.start(track(1, &wav(RATE, &signal[..CUT])));
    b.prepare(track(2, &wav(RATE, &signal[CUT..])));
    let out = b.pull_to_end();
    assert!(out == floats(&signal), "not bit-exact: {} of {} frames", out.len() / 2, signal.len());
    assert_eq!(b.started(), [1, 2]);
    assert_eq!(b.engine.starvations(), 0);
}

#[test]
fn a_join_through_the_converter_is_seamless() {
    let signal = tones(44_100, 150_000);
    let whole = Bench::new(RATE);
    whole.start(track(1, &wav(44_100, &signal)));
    let expected = whole.pull_to_end();
    let cut = Bench::new(RATE);
    cut.start(track(1, &wav(44_100, &signal[..CUT])));
    cut.prepare(track(2, &wav(44_100, &signal[CUT..])));
    let out = cut.pull_to_end();
    assert!(out == expected, "the join changes the converted signal");
}

#[test]
fn a_change_of_rate_leaves_no_gap() {
    let first = tones(44_100, 60_000);
    let second = tones(96_000, 120_000);
    let b = Bench::new(RATE);
    b.start(track(1, &wav(44_100, &first)));
    b.prepare(track(2, &wav(96_000, &second)));
    let out = b.pull_to_end();
    let expected = (60_000u64 * 48_000).div_ceil(44_100) + 60_000;
    assert!((out.len() as i64 / 2 - expected as i64).abs() <= 1, "{} of {expected}", out.len() / 2);
    let border = (60_000u64 * 48_000).div_ceil(44_100) as usize;
    let silent = out[(border - 200) * 2..(border + 200) * 2].chunks(2).filter(|f| f == &[0.0, 0.0]).count();
    assert!(silent < 3, "{silent} silent frames at the border");
}

#[test]
fn seeking_lands_on_the_sample_without_old_sound() {
    let signal = noise(3, 480_000);
    let reference = floats(&signal);
    let b = Bench::new(RATE);
    b.start(track(1, &wav(RATE, &signal)));
    b.pull(10_000);
    let mut worst = Duration::ZERO;
    for target_ms in [5_000u64, 1_000, 9_800, 0, 3_333, 7_777] {
        let started = Instant::now();
        b.engine.seek(ms(target_ms));
        b.engine.sync();
        let out = b.pull(4_800);
        worst = worst.max(started.elapsed());
        let target = target_ms as usize * 48;
        // At most 5 ms of old sound fade out, then the new place fades in for 5 ms.
        let settled = &out[600 * 2..700 * 2];
        let at = find(&reference, settled).expect("sound from neither place");
        // The old part before the jump is as long as the fade: 240 frames, or less.
        let jump = 600 - (at as i64 - target as i64);
        assert!((0..=241).contains(&jump), "seek to {target} landed at {at}, jump {jump}");
    }
    println!("seek, command to 100 ms of audio: worst {worst:?}");
    assert!(worst < ms(120));
}

#[test]
fn seeking_while_paused_stays_silent_and_resumes_at_the_new_place() {
    let signal = noise(4, 300_000);
    let b = Bench::new(RATE);
    b.start(track(1, &wav(RATE, &signal)));
    b.pull(20_000);
    b.engine.pause();
    b.engine.sync();
    b.pull(1_000);
    assert!(b.pull(1_000).iter().all(|&s| s == 0.0));
    b.engine.seek(ms(4_000));
    b.engine.sync();
    assert!(b.pull(1_000).iter().all(|&s| s == 0.0));
    let clock = b.engine.clock();
    assert_eq!((clock.position, clock.running), (ms(4_000), false));
    b.engine.play();
    b.engine.sync();
    let out = b.pull(2_000);
    let at = find(&floats(&signal), &out[1_000 * 2..1_100 * 2]).unwrap();
    assert_eq!(at, 4_000 * 48 + 1_000);
}

#[test]
fn sources_that_cannot_seek_are_read_again() {
    let signal = noise(5, 200_000);
    let b = Bench::new(RATE);
    b.start(troubled(1, &wav(RATE, &signal), None, false));
    b.pull(100_000);
    for target_ms in [3_000usize, 500] {
        b.engine.seek(ms(target_ms as u64));
        b.engine.sync();
        let out = b.pull(1_000);
        let at = find(&floats(&signal), &out[700 * 2..800 * 2]).unwrap();
        assert!((target_ms * 48 + 458..=target_ms * 48 + 700).contains(&at), "{at}");
    }
}

/// The border between the songs is already in the buffer when the queue changes.
fn replace_next(source_rate: u32, frames_before_the_end: usize) -> (Vec<f32>, Vec<f32>, Vec<u64>) {
    let first = tones(source_rate, 60_000);
    let third: Vec<_> = tones(source_rate, 120_000)[60_000..].to_vec();
    let straight = Bench::new(RATE);
    straight.start(track(1, &wav(source_rate, &first)));
    straight.prepare(track(3, &wav(source_rate, &third)));
    let expected = straight.pull_to_end();

    let b = Bench::new(RATE);
    b.start(track(1, &wav(source_rate, &first)));
    b.prepare(track(2, &wav(source_rate, &noise(9, 60_000))));
    let border = (60_000u64 * 48_000).div_ceil(u64::from(source_rate)) as usize;
    let mut out = b.pull(border - frames_before_the_end);
    std::thread::sleep(ms(30));
    // In real time there are at least 40 ms left here for opening a local file. The bench takes the
    // audio faster than that, so it waits.
    if frames_before_the_end > 960 {
        b.prepare(track(3, &wav(source_rate, &third)));
    } else {
        b.engine.set_next(Some(track(3, &wav(source_rate, &third))));
        b.engine.sync();
    }
    out.extend(b.pull_to_end());
    (out, expected, b.started())
}

#[test]
fn next_song_is_replaced_in_the_last_second() {
    for before in [48_000, 24_000, 9_600, 4_800, 2_000] {
        let (out, expected, started) = replace_next(RATE, before);
        assert!(out == expected, "changed {before} frames before the end: a wrong sample was heard");
        assert_eq!(started, [1, 3]);
    }
}

#[test]
fn next_song_is_replaced_behind_the_converter() {
    // 75 ms is the limit here: 27 ms are converted again, and 40 ms must stay in the buffer.
    for before in [48_000, 9_600, 4_800, 3_600] {
        let (out, expected, started) = replace_next(44_100, before);
        assert_eq!(out.len(), expected.len(), "{before}");
        let worst = largest_difference(&out, &expected);
        println!("replaced {before} frames before the end: largest difference {worst:e}");
        assert!(worst < 1e-4, "changed {before} frames before the end: {worst}");
        assert_eq!(started, [1, 3]);
    }
}

#[test]
fn next_song_is_replaced_in_the_last_milliseconds() {
    let (out, _, started) = replace_next(RATE, 300);
    assert_eq!(started.last(), Some(&3));
    let wrong = floats(&noise(9, 60_000));
    assert_eq!(find(&wrong, &out[62_000 * 2..62_050 * 2]), None);
}

#[test]
fn next_song_can_be_removed_in_the_last_second() {
    let first = noise(1, 60_000);
    let b = Bench::new(RATE);
    b.start(track(1, &wav(RATE, &first)));
    b.prepare(track(2, &wav(RATE, &noise(2, 60_000))));
    let mut out = b.pull(60_000 - 5_000);
    std::thread::sleep(ms(30));
    b.engine.set_next(None);
    b.engine.sync();
    out.extend(b.pull_to_end());
    assert!(out == floats(&first));
    assert_eq!(b.started(), [1]);
}

/// Too late to take it back: the music stops, and whoever waits for the end hears of it.
#[test]
fn next_song_can_be_removed_in_the_last_milliseconds() {
    let b = Bench::new(RATE);
    b.start(track(1, &wav(RATE, &noise(1, 60_000))));
    b.prepare(track(2, &wav(RATE, &noise(2, 60_000))));
    b.pull(60_000 - 300);
    std::thread::sleep(ms(30));
    b.engine.set_next(None);
    b.engine.sync();
    assert!(b.saw(|event| *event == Event::Ended));
    assert_eq!(b.started(), [1]);
}

#[test]
fn seeking_back_after_the_next_song_was_joined() {
    let (first, second) = (noise(1, 96_000), noise(2, 96_000));
    let b = Bench::new(RATE);
    b.start(track(1, &wav(RATE, &first)));
    b.prepare(track(2, &wav(RATE, &second)));
    b.pull(96_000 - 4_000);
    std::thread::sleep(ms(30));
    b.engine.seek(ms(1_000));
    b.engine.sync();
    let out = b.pull_to_end();
    let tail = [&floats(&first)[60_000 * 2..], &floats(&second)[..]].concat();
    assert!(out.ends_with(&tail), "after the seek both songs play completely and without a gap");
    assert_eq!(b.started(), [1, 2]);
}

#[test]
fn skipping_uses_the_prepared_song() {
    let (first, second) = (noise(1, 480_000), noise(2, 48_000));
    let b = Bench::new(RATE);
    b.start(track(1, &wav(RATE, &first)));
    let next = track(2, &wav(RATE, &second));
    b.prepare(next.clone());
    b.pull(48_000);
    b.engine.load(next, Duration::ZERO);
    b.engine.sync();
    let out = b.pull_to_end();
    assert!(out.ends_with(&floats(&second)[1_000 * 2..]));
    let heard = out.len() / 2;
    assert!((48_000..=48_241).contains(&heard), "fade of at most 240 frames, then the song: {heard}");
    assert_eq!(b.started(), [1, 2]);
}

#[test]
fn a_song_can_start_anywhere_and_restart_after_the_end() {
    let signal = noise(1, 96_000);
    let b = Bench::new(RATE);
    b.engine.play();
    b.engine.load(track(1, &wav(RATE, &signal)), ms(1_500));
    b.engine.sync();
    // In the middle of a wave, 5 ms fade in; the start of a song is untouched (see below).
    let out = b.pull_to_end();
    assert_eq!(out.len(), 24_000 * 2);
    assert!(out[241 * 2..] == floats(&signal)[72_241 * 2..]);
    b.events.lock().unwrap().clear();
    b.engine.load(track(2, &wav(RATE, &signal)), Duration::ZERO);
    b.engine.sync();
    assert!(b.pull_to_end() == floats(&signal));
}

#[test]
fn many_very_short_songs_play_in_order() {
    let signal = noise(1, 40_000);
    let b = Bench::new(RATE);
    let pieces: Vec<_> = signal.chunks(1_999).collect();
    b.start(track(0, &wav(RATE, pieces[0])));
    let mut out = Vec::new();
    for (i, piece) in pieces.iter().enumerate().skip(1) {
        b.engine.set_next(Some(track(i as u64, &wav(RATE, piece))));
        while !b.saw(|e| matches!(e, Event::Started { ticket, .. } if *ticket == i as u64)) {
            out.extend(b.pull(100));
            // In this order: the last song is so short that it can start and end between two questions.
            let ended = b.saw(|e| *e == Event::Ended);
            if ended && !b.started().contains(&(i as u64)) {
                // The song came too late: the engine had already finished, and needs a new start.
                b.events.lock().unwrap().clear();
                b.engine.load(track(i as u64, &wav(RATE, piece)), Duration::ZERO);
                b.engine.sync();
            }
            // Gives the opening of the next file some time; a fast build would spin here otherwise.
            std::thread::sleep(Duration::from_micros(100));
            assert!(out.len() < 4_000_000, "{:?}", b.all_events());
        }
    }
    out.extend(b.pull_to_end());
    // Silence between songs that were announced too late is allowed here; lost sound is not.
    let heard: Vec<f32> = out.chunks(2).filter(|f| f != &[0.0, 0.0]).flatten().copied().collect();
    let wrong = heard.iter().zip(&floats(&signal)).position(|(a, b)| a != b).map(|i| i / 2);
    assert!(
        heard == floats(&signal),
        "{} of {}, first wrong {wrong:?}: {:?}",
        heard.len() / 2,
        signal.len(),
        b.all_events()
    );
}

#[test]
fn clock_follows_the_audible_song() {
    let b = Bench::new(RATE);
    b.start(track(1, &wav(RATE, &noise(1, 96_000))));
    b.prepare(track(2, &wav(RATE, &noise(2, 96_000))));
    let mut pulled = 0u64;
    for _ in 0..180 {
        b.pull(960);
        pulled += 960;
        let clock = b.engine.clock();
        let (ticket, frame) = if pulled < 96_000 { (1, pulled) } else { (2, pulled - 96_000) };
        // Exactly on the border both songs are right.
        if frame == 0 {
            continue;
        }
        assert_eq!(clock.ticket, Some(ticket));
        let error = clock.position.as_secs_f64() - frame as f64 / 48_000.0;
        // The memory output knows no time, so the clock may be one buffer (20 ms) behind.
        assert!((-0.021..0.001).contains(&error), "{error}");
    }
}

#[test]
fn volume_and_pause_fade_without_clicks() {
    let flat = vec![[16_384i16, 16_384]; 200_000];
    let b = Bench::new(RATE);
    b.start(track(1, &wav(RATE, &flat)));
    let mut out = b.pull(5_000);
    b.engine.set_volume(0.25);
    out.extend(b.pull(5_000));
    assert_eq!(out.last(), Some(&0.125));
    b.engine.pause();
    b.engine.sync();
    out.extend(b.pull(5_000));
    assert_eq!(out.last(), Some(&0.0));
    b.engine.play();
    b.engine.sync();
    out.extend(b.pull(5_000));
    let step = out.chunks(2).zip(out.chunks(2).skip(1)).map(|(a, b)| (a[0] - b[0]).abs()).fold(0.0, f32::max);
    println!("largest step between two samples of a constant signal: {step}");
    assert!(step < 0.0012, "{step}");
}

/// Commands in every order and at every moment. The engine must stay alive and end in a sane state.
#[test]
fn a_thousand_random_commands() {
    let songs: Vec<Arc<Vec<u8>>> = [(48_000u32, 90_000), (44_100, 5_000), (96_000, 200_000), (48_000, 300)]
        .iter()
        .enumerate()
        .map(|(i, &(rate, n))| wav(rate, &noise(i as u64, n)))
        .collect();
    for seed in 1..=12u64 {
        let b = Bench::new(RATE);
        b.start(track(0, &songs[0]));
        let mut x = seed;
        let mut random = |n: u64| {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (x >> 33) % n
        };
        let mut ticket = 0;
        let started = Instant::now();
        for _ in 0..1_000 {
            ticket += 1;
            let song = track(ticket, &songs[random(4) as usize]);
            match random(10) {
                0 | 1 => b.engine.load(song, ms(random(3_000))),
                2..=4 => b.engine.set_next(Some(song)),
                5 => b.engine.set_next(None),
                6 => b.engine.seek(ms(random(5_000))),
                7 => b.engine.play(),
                8 => b.engine.pause(),
                _ => b.engine.set_volume(random(100) as f32 / 100.0),
            }
            if random(3) == 0 {
                let out = b.pull(random(12_000) as usize + 1);
                // Full-scale white noise behind a converter overshoots its own peak. Three times
                // the peak is out of reach for the filter in use.
                assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 3.0));
            }
        }
        let took = started.elapsed();
        // Still in working order: a new song plays completely and exactly.
        let last = noise(77, 20_000);
        b.engine.set_volume(1.0);
        b.engine.stop();
        b.engine.play();
        b.engine.sync();
        b.pull(2_000);
        b.engine.load(track(9_999, &wav(RATE, &last)), Duration::ZERO);
        b.engine.sync();
        b.events.lock().unwrap().clear();
        b.all_events();
        b.events.lock().unwrap().clear();
        let out = b.pull_to_end();
        let wrong = out.iter().zip(&floats(&last)).position(|(a, b)| a != b);
        assert!(out == floats(&last), "seed {seed}: {} values, first wrong {wrong:?}, {:?}", out.len(), b.all_events());
        println!("seed {seed}: 1,000 commands in {took:?}");
    }
}
