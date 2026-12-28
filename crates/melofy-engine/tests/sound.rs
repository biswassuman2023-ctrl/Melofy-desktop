//! What the user can choose about the sound: blending, speed, loudness, silence.

mod support;
use support::*;

use std::sync::Arc;
use std::time::Duration;

use melofy_engine::*;

const RATE: u32 = 48_000;

/// One steady tone, so that every hole and every jump shows.
fn steady(hz: f64, size: f64, seconds: f64) -> Vec<[i16; 2]> {
    (0..(seconds * f64::from(RATE)) as usize)
        .map(|i| {
            let s = (std::f64::consts::TAU * hz * i as f64 / f64::from(RATE)).sin() * size * 32767.0;
            [s as i16; 2]
        })
        .collect()
}

fn file(frames: &[[i16; 2]]) -> Arc<Vec<u8>> {
    wav(RATE, frames)
}

fn blending(seconds: u64) -> Sound {
    Sound { between: Between::Blend(Duration::from_secs(seconds)), ..Sound::default() }
}

/// Mean power of each tenth of a second.
fn tenths(sound: &[f32]) -> Vec<f32> {
    let step = RATE as usize / 10 * 2;
    sound.chunks_exact(step).map(|part| part.iter().map(|s| s * s).sum::<f32>() / step as f32).collect()
}

fn largest_jump(sound: &[f32]) -> f32 {
    sound.chunks_exact(2).zip(sound[2..].chunks_exact(2)).map(|(a, b)| (a[0] - b[0]).abs()).fold(0.0, f32::max)
}

#[test]
fn songs_blend_into_each_other() {
    for second_rate in [48_000, 44_100] {
        let b = Bench::new(RATE);
        b.engine.set_sound(blending(3));
        b.start(track(1, &file(&steady(300.0, 0.5, 10.0))));
        b.prepare(track(2, &wav(second_rate, &steady(500.0, 0.5, 10.0))));
        let out = b.pull_to_end();
        assert_eq!(b.started(), [1, 2]);
        let second = 10.0 * f64::from(RATE) / f64::from(second_rate);
        let seconds = out.len() as f64 / 2.0 / f64::from(RATE);
        assert!((seconds - (10.0 + second - 3.0)).abs() < 0.03, "{seconds} seconds");
        let parts = tenths(&out);
        let inside = &parts[2..parts.len() - 2];
        let (low, high) = inside.iter().fold((f32::MAX, 0f32), |(low, high), p| (low.min(*p), high.max(*p)));
        assert!(low > 0.10 && high < 0.15, "the power moves between {low} and {high}");
        assert!(largest_jump(&out) < 0.06, "a jump of {}", largest_jump(&out));
        assert!(!b.saw(|e| matches!(e, Event::Warning { .. } | Event::Failed { .. })));
        assert_eq!(b.engine.starvations(), 0);
    }
}

#[test]
fn songs_of_one_album_are_not_blended() {
    let signal = noise(4, 400_000);
    let b = Bench::new(RATE);
    b.engine.set_sound(blending(2));
    b.start(track(1, &file(&signal[..200_001])));
    b.prepare(Track { follows: true, ..track(2, &file(&signal[200_001..])) });
    assert!(b.pull_to_end() == floats(&signal));
}

#[test]
fn the_next_song_can_change_while_it_is_blended_in() {
    let b = Bench::new(RATE);
    b.engine.set_sound(blending(4));
    b.start(track(1, &file(&steady(300.0, 0.5, 10.0))));
    b.prepare(track(2, &file(&steady(500.0, 0.5, 10.0))));
    // The blend begins at 6 s; the buffer reaches 250 ms further than the listener.
    b.pull(RATE as usize * 6 - 4_800);
    std::thread::sleep(ms(50));
    b.engine.set_next(Some(track(3, &file(&steady(700.0, 0.5, 10.0)))));
    b.engine.sync();
    b.pull_to_end();
    assert_eq!(b.started(), [1, 3]);
}

#[test]
fn skipping_and_seeking_inside_a_blend() {
    let b = Bench::new(RATE);
    b.engine.set_sound(blending(4));
    b.start(track(1, &file(&steady(300.0, 0.5, 10.0))));
    b.prepare(track(2, &file(&steady(500.0, 0.5, 10.0))));
    b.pull(RATE as usize * 7);
    b.wait_for(|e| matches!(e, Event::Started { ticket: 2, .. }));
    b.engine.sync();
    let clock = b.engine.clock();
    assert_eq!(clock.ticket, Some(2));
    assert!(clock.position.abs_diff(ms(1_000)) < ms(80), "{clock:?}");
    b.engine.seek(ms(5_000));
    b.engine.sync();
    b.pull(4_800);
    b.engine.sync();
    let clock = b.engine.clock();
    assert!(clock.ticket == Some(2) && clock.position.abs_diff(ms(5_100)) < ms(80), "{clock:?}");
    b.pull_to_end();
    assert_eq!(b.started(), [1, 2]);
}

#[test]
fn a_pause_between_songs() {
    let b = Bench::new(RATE);
    b.engine.set_sound(Sound { between: Between::Silence(ms(1_000)), ..Sound::default() });
    b.start(track(1, &file(&noise(1, 60_000))));
    b.prepare(track(2, &file(&noise(2, 60_000))));
    let out = b.pull_to_end();
    assert_eq!(out.len() / 2, 60_000 + 48_000 + 60_000);
    assert!(out[60_000 * 2..108_000 * 2].iter().all(|s| *s == 0.0));
    assert!(out[108_000 * 2..] == floats(&noise(2, 60_000)));
}

#[test]
fn silence_at_the_end_is_left_out() {
    let mut first = noise(1, 200_000);
    first.extend(vec![[0, 0]; 6 * 48_000]);
    let b = Bench::new(RATE);
    b.engine.set_sound(Sound { skip_silence: true, ..Sound::default() });
    b.start(track(1, &file(&first)));
    b.prepare(track(2, &file(&noise(2, 60_000))));
    // Slow enough to look ahead, as a real device is.
    let mut out = Vec::new();
    while out.len() / 2 < 290_000 {
        out.extend(b.pull(2_400));
        std::thread::sleep(if out.len() / 2 > 190_000 { ms(50) } else { ms(2) });
    }
    out.truncate(out.iter().rposition(|s| *s != 0.0).unwrap() + 1);
    let kept = out.len() / 2 - 260_000;
    assert!((24_000..40_000).contains(&kept), "{kept} frames of silence");
    assert!(!b.saw(|e| matches!(e, Event::Warning { .. })));
}

#[test]
fn a_quiet_place_inside_a_song_stays() {
    let mut song = noise(1, 100_000);
    song.extend(vec![[0, 0]; 3 * 48_000]);
    song.extend(noise(3, 60_000));
    let b = Bench::new(RATE);
    b.engine.set_sound(Sound { skip_silence: true, ..Sound::default() });
    b.start(track(1, &file(&song)));
    b.prepare(track(2, &file(&noise(2, 60_000))));
    let out = b.pull_to_end();
    song.extend(noise(2, 60_000));
    assert!(out == floats(&song));
}

#[test]
fn speed_changes_the_time_and_not_the_clock_of_the_song() {
    for speed in [0.5, 0.8, 1.25, 2.0] {
        let b = Bench::new(RATE);
        b.engine.set_sound(Sound { speed, ..Sound::default() });
        b.start(track(1, &file(&steady(300.0, 0.5, 12.0))));
        let out = b.pull(RATE as usize * 4);
        b.engine.sync();
        let place = b.engine.clock().position.as_secs_f32();
        assert!((place - 4.0 * speed).abs() < 0.15, "{speed}: {place}");
        assert!(largest_jump(&out[960..]) < 0.045, "{speed}: a jump of {}", largest_jump(&out[960..]));
        b.engine.seek(ms(1_000));
        b.engine.sync();
        b.pull(RATE as usize);
        b.engine.sync();
        let place = b.engine.clock().position.as_secs_f32();
        assert!((place - 1.0 - speed).abs() < 0.15, "{speed} after a jump: {place}");
        assert_eq!(b.engine.starvations(), 0, "{speed}");
    }
}

#[test]
fn speed_can_change_while_playing_and_songs_still_join() {
    let b = Bench::new(RATE);
    b.start(track(1, &file(&steady(300.0, 0.5, 4.0))));
    b.prepare(track(2, &file(&steady(300.0, 0.5, 4.0))));
    let mut out = b.pull(RATE as usize);
    b.engine.set_sound(Sound { speed: 1.5, ..Sound::default() });
    out.extend(b.pull(RATE as usize * 2));
    b.engine.set_sound(Sound::default());
    out.extend(b.pull_to_end());
    assert_eq!(b.started(), [1, 2]);
    // 8 s of music, 3 of them in two.
    let seconds = out.len() as f32 / 2.0 / RATE as f32;
    assert!((seconds - 7.0).abs() < 0.2, "{seconds}");
    assert!(largest_jump(&out) < 0.045, "a jump of {}", largest_jump(&out));
}

#[test]
fn loud_and_quiet_songs_become_equal() {
    let folder = std::env::temp_dir().join(format!("melofy-level-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let mut levels = Vec::new();
    for (name, size) in [("loud.wav", 0.9), ("quiet.wav", 0.2)] {
        let path = folder.join(name);
        std::fs::write(&path, &**file(&steady(997.0, size, 20.0))).unwrap();
        let b = Bench::new(RATE);
        b.engine.set_sound(Sound { level: true, ..Sound::default() });
        b.start(Track::file(1, &path));
        // The measurement runs beside the music and changes it within the first moments.
        let level = |out: &[f32]| 10.0 * tenths(out).last().unwrap().log10();
        let first = level(&b.pull(RATE as usize / 5));
        for _ in 0..40 {
            if (level(&b.pull(RATE as usize / 5)) - first).abs() > 1.0 {
                break;
            }
            std::thread::sleep(ms(200));
        }
        let out = b.pull(RATE as usize * 4);
        levels.push(10.0 * tenths(&out).last().unwrap().log10());
    }
    std::fs::remove_dir_all(&folder).unwrap();
    println!("{levels:?}");
    assert!((levels[0] - levels[1]).abs() < 0.3, "{levels:?}");
    // Both sides at -14 LUFS together are -17 dB each.
    assert!((levels[0] + 17.0).abs() < 0.5, "{levels:?}");
}

#[test]
fn a_soft_pause_takes_its_time() {
    let b = Bench::new(RATE);
    b.engine.set_sound(Sound { soft_pause: true, ..Sound::default() });
    b.start(track(1, &file(&steady(300.0, 0.5, 5.0))));
    b.pull(24_000);
    b.engine.pause();
    b.engine.sync();
    let out = b.pull(24_000);
    let last = out.iter().rposition(|s| *s != 0.0).unwrap() / 2;
    assert!((11_900..=12_000).contains(&last), "{last}");
    assert!(largest_jump(&out) < 0.03);
}

/// Every new kind of command, while everything else happens too.
#[test]
fn many_random_changes_never_stop_the_engine() {
    let b = Bench::new(RATE);
    let songs = [file(&noise(1, 90_000)), wav(44_100, &tones(44_100, 120_000)), file(&steady(300.0, 0.4, 3.0))];
    let mut x = 7u64;
    let mut dice = |n: u64| {
        x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (x >> 33) % n
    };
    b.start(track(1, &songs[0]));
    for ticket in 2..400 {
        let song = &songs[dice(3) as usize];
        match dice(8) {
            0 => b.engine.load(track(ticket, song), ms(dice(2_000))),
            1 | 2 => b.engine.set_next(Some(track(ticket, song))),
            3 => b.engine.seek(ms(dice(3_000))),
            4 => b.engine.pause(),
            5 => b.engine.set_device(None),
            _ => b.engine.set_sound(Sound {
                between: [Between::Gapless, Between::Blend(ms(1_200)), Between::Silence(ms(300))][dice(3) as usize],
                speed: [0.5, 1.0, 1.0, 1.7, 2.0][dice(5) as usize],
                skip_silence: dice(2) == 0,
                soft_pause: dice(2) == 0,
                bands: (dice(2) == 0).then_some([3.0; BANDS]),
                ..Sound::default()
            }),
        }
        b.pull(dice(20_000) as usize);
        b.engine.play();
    }
    b.engine.sync();
    b.engine.load(track(1_000, &songs[0]), Duration::ZERO);
    b.engine.set_sound(Sound::default());
    b.engine.play();
    b.pull(48_000);
    b.wait_for(|e| matches!(e, Event::Started { ticket: 1_000, .. }));
}
