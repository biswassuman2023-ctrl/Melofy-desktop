//! Broken files, slow and failing sources, a lost device: the player explains, goes on, and never
//! hangs.

mod support;
use support::*;

use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::*};
use std::time::{Duration, Instant};

use melofy_engine::*;

const RATE: u32 = 48_000;

fn failed(ticket: u64, reason: Reason) -> impl Fn(&Event) -> bool {
    move |e| *e == Event::Failed { ticket, reason }
}

/// The bad song comes first and in second place; the good song must play completely after it.
fn goes_on_after(bad: impl Fn(u64) -> Track, reason: Reason) {
    let good = noise(1, 60_000);
    let data = wav(RATE, &good);
    let b = Bench::new(RATE);
    b.start(bad(1));
    b.engine.set_next(Some(track(2, &data)));
    b.wait_for(failed(1, reason));
    b.engine.sync();
    if b.saw(|e| *e == Event::Ended) {
        // It failed before the next song was named. Then the engine has ended, and whoever owns the
        // queue starts the next song, as the session does.
        b.events.lock().unwrap().clear();
        b.engine.load(track(2, &data), Duration::ZERO);
        b.engine.sync();
    }
    let out = b.pull_to_end();
    let wanted = floats(&good);
    let from = out.len().saturating_sub(wanted.len());
    let wrong = out[from..].iter().zip(&wanted).position(|(a, b)| a != b).map(|i| i / 2);
    assert!(
        out.ends_with(&wanted),
        "the next song is not complete: {} samples, first wrong {wrong:?}, buffer ran empty {} times, {:?}",
        out.len(),
        b.engine.starvations(),
        b.all_events()
    );

    let b = Bench::new(RATE);
    b.start(track(1, &data));
    b.engine.set_next(Some(bad(2)));
    b.wait_for(failed(2, reason));
    b.prepare(track(3, &data));
    let out = b.pull_to_end();
    assert!(out == [floats(&good), floats(&good)].concat(), "a gap or a loss around the bad song");
}

fn bytes(ticket: u64, data: Vec<u8>) -> Track {
    track(ticket, &Arc::new(data))
}

#[test]
fn missing_file() {
    goes_on_after(|t| Track::file(t, "C:/no such folder/no such file.flac"), Reason::NotFound);
}

#[test]
fn empty_file() {
    goes_on_after(|t| bytes(t, Vec::new()), Reason::Empty);
}

#[test]
fn text_instead_of_audio() {
    goes_on_after(|t| bytes(t, b"This is a shopping list. Eggs, milk, bread. ".repeat(500)), Reason::NotAudio);
}

#[test]
fn header_without_audio() {
    goes_on_after(|t| bytes(t, wav(RATE, &[]).to_vec()), Reason::Empty);
}

#[test]
fn absurd_header() {
    let mut data = wav(RATE, &noise(1, 1000)).to_vec();
    data[24..28].copy_from_slice(&u32::MAX.to_le_bytes());
    let b = Bench::new(RATE);
    b.start(bytes(1, data));
    b.pull_to_end();
    assert!(b.saw(|e| matches!(e, Event::Failed { ticket: 1, .. })), "{:?}", b.all_events());
}

#[test]
fn cut_off_file_plays_what_is_there_and_says_so() {
    let signal = noise(1, 96_000);
    let mut data = wav(RATE, &signal).to_vec();
    data.truncate(44 + 50_000 * 4);
    let b = Bench::new(RATE);
    b.start(bytes(1, data));
    b.prepare(track(2, &wav(RATE, &signal)));
    let out = b.pull_to_end();
    let expected = [&floats(&signal)[..100_000], &floats(&signal)[..]].concat();
    assert!(out == expected, "{} of {}", out.len(), expected.len());
    assert!(b.saw(|e| *e == Event::Warning { ticket: 1, warning: Warning::CutOff }));
}

/// The source blocks for ever in the middle of the song. This is the case that decides whether
/// decoding may happen on the thread that takes the commands.
#[test]
fn a_stuck_source_cannot_block_the_player() {
    let stuck = Arc::new(AtomicBool::new(true));
    let gate = stuck.clone();
    let trouble: Trouble = Arc::new(move |at| {
        while at > 200_000 && gate.load(Acquire) {
            std::thread::sleep(ms(5));
        }
        Ok(())
    });
    let b = Bench::new(RATE);
    b.start(troubled(1, &wav(RATE, &noise(1, 480_000)), Some(trouble), true));
    while b.probe.try_pull(480, ms(300)).is_some() {}
    b.wait_for(|e| *e == Event::State(State::Buffering));
    let good = noise(2, 48_000);
    let asked = Instant::now();
    b.engine.load(track(2, &wav(RATE, &good)), Duration::ZERO);
    b.pull(480);
    let took = asked.elapsed();
    println!("skip away from a stuck source: {took:?} until sound");
    // A generous limit, because the test also has to pass on a busy computer.
    assert!(took < ms(1_000), "{took:?}");
    assert!(b.pull_to_end().ends_with(&floats(&good)[2_000..]));
    stuck.store(false, Release);
}

#[test]
fn a_slow_source_buffers_and_loses_nothing() {
    // Four times slower than needed for the first second, then fast.
    let begin = Instant::now();
    let trouble: Trouble = Arc::new(move |at| {
        if (60_000..200_000).contains(&at) && begin.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(ms(250));
        }
        Ok(())
    });
    let signal = noise(1, 240_000);
    let b = Bench::new(RATE);
    b.start(troubled(1, &wav(RATE, &signal), Some(trouble), true));
    // Take audio in real time, like a device: holes become silence.
    let mut heard = Vec::new();
    let mut due = Instant::now();
    while !b.saw(|e| *e == Event::Ended) {
        heard.extend(b.probe.pull_now(480));
        due += ms(10);
        std::thread::sleep(due.saturating_duration_since(Instant::now()));
        assert!(heard.len() < 48_000 * 2 * 30, "{:?}", b.all_events());
    }
    let sound: Vec<f32> = heard.chunks(2).filter(|f| f != &[0.0, 0.0]).flatten().copied().collect();
    let times = b.engine.starvations() as usize;
    println!("buffer ran empty {times} times");
    // Every sample is there and in its place. After each hole, 5 ms fade in.
    let signal = floats(&signal);
    assert_eq!(sound.len(), signal.len(), "sound was lost or repeated");
    let faded = sound.iter().zip(&signal).filter(|(a, b)| a != b);
    let mut count = 0;
    for (a, b) in faded {
        assert!(a.abs() <= b.abs() && a * b >= 0.0, "another place of the song");
        count += 1;
    }
    assert!(count <= times * 241 * 2, "{count} samples faded");
    assert!(b.saw(|e| *e == Event::State(State::Buffering)));
}

#[test]
fn a_source_that_fails_and_returns() {
    let failures = Arc::new(AtomicU32::new(0));
    let count = failures.clone();
    let trouble: Trouble = Arc::new(move |at| {
        // Every read after 100 KB fails, until six attempts were made. Then again after 400 KB.
        let limit = if at > 400_000 { 12 } else { 6 };
        if at > 100_000 && count.load(Relaxed) < limit {
            count.fetch_add(1, Relaxed);
            return Err(io::ErrorKind::ConnectionReset.into());
        }
        Ok(())
    });
    let signal = noise(1, 240_000);
    let b = Bench::with(RATE, Config { patience: Duration::from_secs(6), ..Config::default() });
    b.start(troubled(1, &wav(RATE, &signal), Some(trouble), true));
    assert!(b.pull_to_end() == floats(&signal), "not every sample arrived");
    assert_eq!(failures.load(Relaxed), 12);
    assert!(!b.saw(|e| matches!(e, Event::Failed { .. })));
}

#[test]
fn a_source_that_never_returns_is_given_up() {
    let trouble: Trouble = Arc::new(|at| if at > 300_000 { Err(io::ErrorKind::TimedOut.into()) } else { Ok(()) });
    let (signal, good) = (noise(1, 240_000), noise(2, 48_000));
    let b = Bench::with(RATE, Config { patience: ms(500), ..Config::default() });
    b.start(troubled(1, &wav(RATE, &signal), Some(trouble), true));
    b.engine.set_next(Some(track(2, &wav(RATE, &good))));
    let out = b.pull_to_end();
    assert!(b.saw(failed(1, Reason::SourceLost)));
    assert!(out.ends_with(&floats(&good)));
    assert!(out[..140_000] == floats(&signal)[..140_000]);
}

#[test]
fn the_device_disappears_and_another_one_continues() {
    let signal = noise(1, 480_000);
    let reference = floats(&signal);
    let b = Bench::new(RATE);
    b.start(track(1, &wav(RATE, &signal)));
    b.prepare(track(2, &wav(RATE, &noise(2, 48_000))));
    b.pull(100_000);
    b.probe.unplug(RATE);
    b.wait_for(|e| matches!(e, Event::OutputLost(_)));
    // Commands work without a device.
    b.engine.sync();
    let place = b.engine.clock().position;
    std::thread::sleep(ms(100));
    b.probe.plug_in();
    b.wait_for(|e| matches!(e, Event::OutputBack { .. }));
    let out = b.pull(5_000);
    let at = find(&reference, &out[1_000 * 2..1_100 * 2]).expect("the same song") - 1_000;
    println!("lost at frame 100000, continued at {at}; clock said {place:?}");
    assert!((98_000..=100_000).contains(&at), "{at}");
    assert_eq!(b.started(), [1]);
    b.pull_to_end();
    assert_eq!(b.started(), [1, 2]);
}

#[test]
fn the_new_device_has_another_rate() {
    let b = Bench::new(RATE);
    b.start(track(1, &wav(RATE, &tones(RATE, 240_000))));
    b.pull(48_000);
    b.probe.unplug(44_100);
    b.probe.plug_in();
    b.wait_for(|e| *e == Event::OutputBack { rate: 44_100 });
    let rest = b.pull_to_end().len() as f64 / 2.0 / 44_100.0;
    assert!((rest - 4.0).abs() < 0.05, "four seconds are left, {rest} were played");
}

#[test]
fn the_device_is_lost_during_the_join() {
    let (first, second) = (noise(1, 96_000), noise(2, 96_000));
    let b = Bench::new(RATE);
    b.start(track(1, &wav(RATE, &first)));
    b.prepare(track(2, &wav(RATE, &second)));
    b.pull(93_000);
    std::thread::sleep(ms(30));
    b.probe.unplug(RATE);
    b.probe.plug_in();
    b.wait_for(|e| matches!(e, Event::OutputBack { .. }));
    let out = b.pull_to_end();
    assert!(out.ends_with(&[&floats(&first)[93_500 * 2..], &floats(&second)[..]].concat()));
    assert_eq!(b.started(), [1, 2]);
}

#[test]
fn no_device_at_the_start() {
    let signal = noise(1, 48_000);
    let b = Bench::new(RATE);
    b.probe.unplug(RATE);
    b.start(track(1, &wav(RATE, &signal)));
    b.wait_for(|e| matches!(e, Event::OutputLost(_)));
    b.probe.plug_in();
    assert!(b.pull_to_end() == floats(&signal));
}

/// Any byte of a header can be wrong. Nothing may panic, hang or use much memory.
#[test]
fn damaged_headers() {
    let good = wav(RATE, &noise(1, 3_000));
    let b = Bench::new(RATE);
    b.engine.play();
    for i in 0..44u64 {
        for value in [0, 0x7f, 0xff] {
            let mut data = good.to_vec();
            data[i as usize] = value;
            b.events.lock().unwrap().clear();
            b.engine.load(bytes(i * 3 + 1, data), Duration::ZERO);
            b.engine.sync();
            b.pull_to_end();
        }
    }
}

/// The place after a jump cannot be read, as when a server refuses the rest of a song.
#[test]
fn a_jump_into_a_broken_part_announces_the_next_song() {
    let long = wav(RATE, &noise(1, 960_000));
    let good = noise(2, 60_000);
    let broken = |at: u64| if at > 2_000_000 { Err(io::ErrorKind::PermissionDenied.into()) } else { Ok(()) };
    let b = Bench::new(RATE);
    b.start(troubled(1, &long, Some(Arc::new(broken)), true));
    b.prepare(track(2, &wav(RATE, &good)));
    b.pull(4_800);
    assert_eq!(b.started(), [1]);
    b.engine.seek(ms(16_000));
    b.wait_for(|e| matches!(e, Event::Failed { ticket: 1, .. }));
    let out = b.pull_to_end();
    assert!(out.ends_with(&floats(&good)));
    assert_eq!(b.started(), [1, 2], "{:?}", b.all_events());
}
