//! Whole songs from the real YouTube Music through the real engine, without a sound card.

use std::sync::Mutex;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use melofy_core::opener;
use melofy_engine::{Config, Engine, Event, MemoryOutput, Track};
use melofy_net::HttpClient;
use melofy_provider_api::Provider;
use melofy_providers::YouTubeMusic;
use melofy_providers::youtube::Filter;

const RATE: u32 = 48_000;

#[test]
#[ignore = "needs the internet and the real service"]
fn whole_songs() {
    let client = HttpClient::new();
    let music = YouTubeMusic::new(client.clone());
    let searches = [
        "blinding lights the weeknd",
        "tum hi ho arijit singh",
        "despacito luis fonsi",
        "tamally maak amr diab",
        "yoru ni kakeru yoasobi",
        "clair de lune debussy",
        "dynamite bts",
        "bohemian rhapsody queen",
    ];
    let failures = Mutex::new(Vec::new());
    for text in searches {
        let begin = Instant::now();
        let songs = music.find(text, Filter::Songs, 5).unwrap();
        let (song, searched) = (&songs[0], begin.elapsed());

        let begin = Instant::now();
        let media = match music.open(&song.id) {
            Ok(media) => media,
            Err(error) => {
                println!("{text}: {error}");
                failures.lock().unwrap().push(text);
                continue;
            }
        };
        let (container, bytes, asked) = (media.container, media.length, begin.elapsed());
        let (output, probe) = MemoryOutput::new(RATE);
        let (send, events) = channel();
        let engine = Engine::new(Box::new(output), Config::default(), move |event| {
            let _ = send.send(event);
        })
        .unwrap();
        engine.load(Track { ticket: 1, open: opener(media, client.clone()), follows: false }, Duration::ZERO);
        engine.play();
        let begin = Instant::now();
        let mut first = None;
        let (mut heard, mut loud, mut frames, mut codec, mut trouble) = (0u64, 0u64, None, "", Vec::new());
        'song: loop {
            if let Some(out) = probe.try_pull(4_800, Duration::from_millis(50)) {
                heard += 4_800;
                if out.iter().any(|s| s.abs() > 0.001) {
                    first.get_or_insert_with(|| begin.elapsed());
                    loud = heard;
                }
            }
            while let Ok(event) = events.try_recv() {
                match event {
                    Event::Started { length, codec: name, .. } => (frames, codec) = (length, name),
                    Event::Ended => break 'song,
                    Event::Failed { .. } | Event::Warning { .. } => trouble.push(event),
                    _ => {}
                }
            }
            assert!(begin.elapsed() < Duration::from_secs(120), "{text} never ends");
        }
        let stated = song.duration.unwrap_or_default().as_secs_f64();
        let length = frames.unwrap_or_default().as_secs_f64();
        let sound = loud as f64 / f64::from(RATE);
        println!(
            "{:<32} search {searched:.0?}, address {asked:.0?}, first sound {:.0?}, whole song {:.1?}, {codec} {container:?} {:.1} MB, stated {stated:.0} s, file {length:.1} s, heard until {sound:.1} s {trouble:?}",
            song.title,
            first.unwrap_or_default(),
            begin.elapsed(),
            bytes.unwrap_or(0) as f64 / 1e6,
        );
        if !trouble.is_empty() || (length - stated).abs() > 2.0 || length - sound > 15.0 {
            failures.lock().unwrap().push(text);
        }
    }
    assert!(failures.lock().unwrap().is_empty(), "{failures:?}");
}

/// Jumps to many places soon after one another, as somebody does who looks for a passage.
#[test]
#[ignore = "needs the internet and the real service"]
fn jumps() {
    let client = HttpClient::new();
    let music = YouTubeMusic::new(client.clone());
    let mut slowest = Duration::ZERO;
    let mut stuck = Vec::new();
    for text in ["tamally maak amr diab", "blinding lights the weeknd", "群青 yoasobi"] {
        let song = music.find(text, Filter::Songs, 5).unwrap().remove(0);
        let media = music.open(&song.id).unwrap();
        let (output, probe) = MemoryOutput::new(RATE);
        let (send, events) = channel();
        let engine = Engine::new(Box::new(output), Config::default(), move |event| {
            let _ = send.send(event);
        })
        .unwrap();
        engine.load(Track { ticket: 1, open: opener(media, client.clone()), follows: false }, Duration::ZERO);
        engine.play();
        probe.pull(4_800);
        for (i, second) in [100u64, 30, 170, 101, 5, 150, 151, 60, 190, 0, 120, 45].into_iter().enumerate() {
            let begin = Instant::now();
            engine.seek(Duration::from_secs(second));
            // Some jumps come before the last one is done.
            if i % 3 == 1 {
                std::thread::sleep(Duration::from_millis(20));
                engine.seek(Duration::from_secs(second + 7));
            }
            engine.sync();
            if probe.try_pull(9_600, Duration::from_secs(6)).is_none() {
                let seen: Vec<Event> = events.try_iter().collect();
                stuck.push(format!("{} at {second} s: {:?} {seen:?}", song.title, engine.clock()));
                break;
            }
            slowest = slowest.max(begin.elapsed());
        }
        println!("{}: slowest jump {slowest:.0?}", song.title);
    }
    assert!(stuck.is_empty(), "{stuck:#?}");
}
