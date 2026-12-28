//! The session with the real engine, a memory output and songs made of noise. No window, no device.

use std::io::Cursor;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use melofy_api::*;
use melofy_core::Session;
use melofy_engine::{Cancel, Config, MemoryOutput, MemoryProbe, OpenSource, Source};

const RATE: u32 = 48_000;
/// Song number 90 and above are missing files, 80 to 89 have no audio at all.
const BROKEN: u32 = 90;
const SILENT: u32 = 80;

struct Memory(Cursor<Vec<u8>>);
impl std::io::Read for Memory {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        self.0.read(b)
    }
}
impl std::io::Seek for Memory {
    fn seek(&mut self, to: std::io::SeekFrom) -> std::io::Result<u64> {
        self.0.seek(to)
    }
}
impl Source for Memory {
    fn byte_len(&self) -> Option<u64> {
        Some(self.0.get_ref().len() as u64)
    }
    fn is_seekable(&self) -> bool {
        true
    }
}

/// A constant level names the song: song n has the value (n + 1) / 100.
fn wav(song: u32, frames: u32) -> Vec<u8> {
    let bytes = frames * 4;
    let mut w = Vec::new();
    w.extend(b"RIFF");
    w.extend((36 + bytes).to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes());
    w.extend([1u8, 0, 2, 0]);
    w.extend(RATE.to_le_bytes());
    w.extend((RATE * 4).to_le_bytes());
    w.extend([4u8, 0, 16, 0]);
    w.extend(b"data");
    w.extend(bytes.to_le_bytes());
    let v = ((song + 1) as f32 / 100.0 * 32768.0) as i16;
    for _ in 0..frames * 2 {
        w.extend(v.to_le_bytes());
    }
    w
}

struct Shelf;
impl Library for Shelf {
    fn albums(&self, _: &str, _: Sort) -> Arc<[AlbumId]> {
        Arc::new([])
    }
    fn songs(&self, _: &str, _: Sort) -> Arc<[SongId]> {
        (0..8).map(SongId).collect()
    }
    fn artists(&self, _: &str) -> Arc<[ArtistId]> {
        Arc::new([])
    }
    fn playlists(&self, _: &str) -> Arc<[PlaylistId]> {
        Arc::new([])
    }
    fn album(&self, _: AlbumId) -> Option<Album> {
        None
    }
    fn song(&self, id: SongId) -> Option<Song> {
        Some(Song {
            id,
            title: format!("Song {}", id.0).into(),
            artist: "Nobody".into(),
            album: AlbumId(0),
            album_title: "Album".into(),
            track: 1,
            length: Duration::from_secs(1),
            playable: !(SILENT..BROKEN).contains(&id.0),
        })
    }
    fn artist(&self, _: ArtistId) -> Option<Artist> {
        None
    }
    fn playlist(&self, _: PlaylistId) -> Option<Playlist> {
        None
    }
    /// Album 0: songs 0 to 3. Album 1: 10, broken, silent, 11. Album 2: silent only.
    fn album_songs(&self, id: AlbumId) -> Arc<[SongId]> {
        match id.0 {
            0 => (0..4).map(SongId).collect(),
            1 => [10, 90, 80, 11].map(SongId).into(),
            2 => [81, 82].map(SongId).into(),
            _ => Arc::new([]),
        }
    }
    fn playlist_songs(&self, _: PlaylistId) -> Arc<[SongId]> {
        Arc::new([])
    }
    fn artist_albums(&self, _: ArtistId) -> Arc<[AlbumId]> {
        Arc::new([])
    }
    fn cover(&self, _: AlbumId, _: u32) -> Option<Cover> {
        None
    }
    fn lyrics(&self, _: SongId) -> Option<Arc<Lyrics>> {
        None
    }
    fn file(&self, _: SongId) -> Option<PathBuf> {
        None
    }
}

struct Bench {
    session: Session,
    probe: MemoryProbe,
    /// The left channel of everything that was heard.
    tape: Mutex<Vec<f32>>,
}

impl Bench {
    fn new() -> Self {
        let (output, probe) = MemoryOutput::new(RATE);
        let resolve = |song: SongId| -> Option<Arc<OpenSource>> {
            if (SILENT..BROKEN).contains(&song.0) {
                return None;
            }
            Some(Arc::new(move |_: &Cancel| {
                if song.0 >= BROKEN {
                    return Err(std::io::ErrorKind::NotFound.into());
                }
                Ok(Box::new(Memory(Cursor::new(wav(song.0, RATE)))) as Box<dyn Source>)
            }))
        };
        let session = Session::with(Arc::new(Shelf), Arc::new(resolve), Box::new(output), Config::default(), 1.0);
        Self { session: session.unwrap(), probe, tape: Mutex::default() }
    }

    fn until(&self, what: &str, test: impl Fn(&PlayerSnapshot, &QueueSnapshot) -> bool) {
        let begin = Instant::now();
        loop {
            let (p, q) = (self.session.player(), self.session.queue());
            if test(&p, &q) {
                return;
            }
            assert!(begin.elapsed() < Duration::from_secs(10), "{what}: {:?} {p:?} {q:?}", self.probe.describe());
            // The device goes on taking audio, faster than a real one.
            self.listen(480);
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn song(&self, n: u32) {
        self.until(&format!("song {n}"), |p, q| {
            p.song.as_ref().is_some_and(|s| s.id.0 == n) && q.current.is_some_and(|e| e.song.0 == n)
        });
    }

    fn send(&self, c: Command) {
        self.session.send(c);
    }

    /// Takes up to `frames`, as long as audio is ready.
    fn listen(&self, frames: usize) {
        for _ in 0..frames {
            let Some(f) = self.probe.try_pull(1, Duration::from_millis(1)) else { return };
            self.tape.lock().unwrap().push(f[0]);
        }
    }

    fn heard(&self, frames: usize) -> Vec<(u32, usize)> {
        let out = self.probe.pull(frames);
        self.tape.lock().unwrap().extend(out.iter().step_by(2));
        songs_in(&out.iter().step_by(2).copied().collect::<Vec<_>>())
    }
}

/// The songs in the audio, in order, with their length in frames.
fn songs_in(audio: &[f32]) -> Vec<(u32, usize)> {
    let mut list: Vec<(u32, usize)> = Vec::new();
    for f in audio {
        let n = (f * 100.0).round() as u32;
        match list.last_mut() {
            Some((last, count)) if *last == n => *count += 1,
            _ => list.push((n, 1)),
        }
    }
    list.iter().filter(|x| x.0 > 0 && x.1 > 500).map(|&(n, c)| (n - 1, c)).collect()
}

/// The storage of the settings, in memory.
#[derive(Default)]
struct Drawer(Mutex<std::collections::HashMap<&'static str, String>>);
impl SettingStorage for Drawer {
    fn load(&self, name: &str) -> Option<String> {
        self.0.lock().unwrap().get(name).cloned()
    }
    fn save(&self, name: &'static str, value: String) {
        self.0.lock().unwrap().insert(name, value);
    }
}

fn settings() -> Settings {
    Settings { autoplay: false, same_loudness: false, soft_pause: false, ..Settings::default() }
}

fn configure(settings: Settings) -> Command {
    Command::Configure(Box::new(settings))
}

#[test]
fn similar_songs_follow_when_the_queue_ends() {
    let b = Bench::new();
    b.send(configure(Settings { autoplay: true, ..settings() }));
    b.send(album(0));
    // Songs 4 to 7 are in the library and not on the album.
    b.until("more songs", |_, q| q.current.is_some_and(|e| e.song.0 == 3) && q.upcoming.len() == 4);
    let mut more: Vec<u32> = b.session.queue().upcoming.iter().map(|e| e.song.0).collect();
    more.sort_unstable();
    assert_eq!(more, [4, 5, 6, 7]);
    // Who clears the queue wants the music to end.
    b.send(Command::ClearUpcoming);
    b.until("the end", |p, q| p.state == PlayState::Idle && q.upcoming.is_empty());
}

#[test]
fn the_queue_comes_back_after_a_restart() {
    let drawer = Arc::new(Drawer::default());
    {
        let b = Bench::new();
        b.send(configure(settings()));
        b.session.remember(drawer.clone());
        b.send(Command::SetRepeat(Repeat::All));
        b.send(album(0));
        b.send(Command::Next);
        b.send(Command::AddToQueue(SongId(20)));
        b.song(1);
        b.send(Command::Pause);
        b.send(Command::SeekTo(Duration::from_millis(600)));
        b.until("the place", |p, _| p.state == PlayState::Paused && p.position.position.as_millis() == 600);
    }
    let b = Bench::new();
    b.send(configure(settings()));
    b.session.remember(drawer.clone());
    b.until("the old queue", |p, q| p.state == PlayState::Paused && q.current.is_some_and(|e| e.song.0 == 1));
    let (p, q) = (b.session.player(), b.session.queue());
    assert_eq!((p.position.position.as_millis(), p.repeat, p.position.running), (600, Repeat::All, false));
    assert_eq!(q.upcoming.iter().map(|e| e.song.0).collect::<Vec<_>>(), [20, 2, 3]);
    assert_eq!(b.probe.opened(), 0, "nothing is opened before the user wants to hear it");
    b.send(Command::Play);
    b.until("it plays on", |p, _| p.position.running && p.position.now() >= Duration::from_millis(600));

    // Without the wish, nothing comes back.
    let b = Bench::new();
    b.send(configure(Settings { resume: false, ..settings() }));
    b.session.remember(drawer);
    std::thread::sleep(Duration::from_millis(50));
    assert!(b.session.queue().current.is_none());
}

#[test]
fn the_sleep_timer_stops_the_music() {
    let b = Bench::new();
    b.send(album(0));
    b.song(0);
    b.send(Command::Sleep(Some(Sleep::After(Duration::from_millis(300)))));
    b.until("the timer", |p, _| matches!(p.sleep, Some(SleepTimer::At(_))));
    b.until("silence", |p, _| p.state == PlayState::Paused && p.sleep.is_none());
    b.send(Command::Play);
    b.until("music again", |p, _| p.position.running);
    // At the full volume, although it was turned down before.
    let tape = b.probe.pull(4_800);
    assert!(tape.iter().any(|s| *s > 0.0099), "{:?}", &tape[9_000..9_010]);

    // From the beginning, so that the end of a song is not reached in the same moment.
    b.send(album(0));
    b.send(Command::Sleep(Some(Sleep::EndOfSong)));
    b.until("the next song waits", |p, q| {
        p.state == PlayState::Paused && p.sleep.is_none() && q.current.is_some_and(|e| e.song.0 == 1)
    });
    b.send(Command::Play);
    b.until("it plays", |p, _| p.position.running);
}

#[test]
fn the_clock_knows_the_speed() {
    let b = Bench::new();
    b.send(configure(Settings { speed: 2.0, ..settings() }));
    b.send(album(0));
    b.until("playing", |p, _| p.position.running && p.position.speed == 2.0);
}

fn album(n: u32) -> Command {
    Command::PlayAlbum { album: AlbumId(n), from: None }
}

#[test]
fn an_album_plays_without_gaps_and_stops() {
    let b = Bench::new();
    b.send(album(0));
    b.song(0);
    b.until("the end", |p, _| p.song.as_ref().is_some_and(|s| s.id.0 == 3) && p.state == PlayState::Idle);
    let tape = b.tape.lock().unwrap();
    let n = RATE as usize;
    assert_eq!(songs_in(&tape), [(0, n), (1, n), (2, n), (3, n)]);
    let first = tape.iter().position(|&s| s != 0.0).unwrap();
    assert!(tape[first..first + 4 * n].iter().all(|&s| s != 0.0), "a gap");
}

#[test]
fn next_previous_and_seek() {
    let b = Bench::new();
    b.send(album(0));
    b.song(0);
    b.until("playing", |p, _| p.state == PlayState::Playing);
    b.send(Command::Next);
    b.song(1);
    b.send(Command::Next);
    b.song(2);
    b.until("early in the song", |p, _| p.position.now() < Duration::from_secs(1));
    b.send(Command::Previous);
    b.song(1);
    b.send(Command::SeekTo(Duration::from_millis(500)));
    b.until("the new place", |p, _| p.position.now() >= Duration::from_millis(500));
    b.send(Command::Next);
    b.send(Command::Next);
    b.send(Command::Next);
    b.until("behind the last song", |p, _| p.state == PlayState::Idle);
}

#[test]
fn the_queue_can_change_while_a_song_plays() {
    let b = Bench::new();
    b.send(album(0));
    b.song(0);
    b.heard(RATE as usize / 2);
    b.send(Command::PlayNext(SongId(20)));
    b.send(Command::AddToQueue(SongId(21)));
    b.until("two songs more", |_, q| q.upcoming.iter().map(|e| e.song.0).collect::<Vec<_>>() == [20, 21, 1, 2, 3]);
    b.heard(RATE as usize);
    b.song(20);
    let id = b.session.queue().upcoming[0].id;
    b.send(Command::RemoveFromQueue(id));
    b.until("one less", |_, q| q.upcoming[0].song.0 == 1);
    b.heard(RATE as usize);
    b.song(1);
    b.send(Command::SetRepeat(Repeat::One));
    b.until("repeat", |p, _| p.repeat == Repeat::One);
    b.heard(RATE as usize);
    b.heard(RATE as usize);
    b.song(1);
    let last = b.session.queue().upcoming.last().unwrap().id;
    b.send(Command::JumpTo(last));
    b.song(3);
}

#[test]
fn songs_that_cannot_play_are_reported_and_passed_over() {
    let b = Bench::new();
    b.send(album(1));
    b.song(10);
    b.until("a message", |p, _| {
        p.notice.as_ref().is_some_and(|n| n.problem == Problem::NotFound && n.song.as_deref() == Some("Song 90"))
    });
    b.heard(RATE as usize);
    b.heard(1_000);
    b.song(11);
    // The broken song itself.
    b.send(Command::PlaySong(SongId(91)));
    b.until("a message", |p, _| p.notice.as_ref().is_some_and(|n| n.song.as_deref() == Some("Song 91")));
    b.until("nothing to play", |p, _| p.state == PlayState::Idle);
    b.send(album(2));
    b.until("a message", |p, _| {
        p.state == PlayState::Idle && p.notice.as_ref().is_some_and(|n| n.problem == Problem::DemoOnly)
    });
    // And it still works.
    b.send(Command::PlaySong(SongId(5)));
    b.song(5);
    b.until("playing", |p, _| p.state == PlayState::Playing);
}

#[test]
fn play_pause_volume_and_play_again_after_the_end() {
    let b = Bench::new();
    b.send(Command::PlaySong(SongId(7)));
    b.until("playing", |p, _| p.state == PlayState::Playing);
    b.send(Command::TogglePlay);
    b.until("paused", |p, _| p.state == PlayState::Paused && !p.position.running);
    b.send(Command::SetVolume(0.5));
    b.send(Command::TogglePlay);
    b.until("playing", |p, _| p.state == PlayState::Playing && p.position.running && p.volume == 0.5);
    let out = b.probe.pull(4_000);
    // Half the way on the slider is 10 dB less.
    assert!((out[7_999] / 0.08 - 0.316).abs() < 0.01, "{}", out[7_999]);
    b.probe.pull(RATE as usize);
    b.until("the end", |p, _| p.state == PlayState::Idle);
    b.send(Command::TogglePlay);
    b.until("again", |p, _| p.state == PlayState::Playing);
}

/// Commands without any pause between them. The session must stay alive and tell the truth.
#[test]
fn a_thousand_random_commands() {
    let b = Bench::new();
    let mut x = 99u64;
    let mut random = |n: u64| {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (x >> 33) % n
    };
    for _ in 0..1_000 {
        let any = SongId([0, 1, 2, 3, 80, 90][random(6) as usize]);
        let entry = b.session.queue().upcoming.last().map(|e| e.id);
        b.send(match random(16) {
            0 => album(random(3) as u32),
            1 => Command::PlaySong(any),
            2 => Command::PlayNext(any),
            3 => Command::AddToQueue(any),
            4 => entry.map_or(Command::Play, Command::RemoveFromQueue),
            5 => entry.map_or(Command::Play, Command::JumpTo),
            6 => Command::TogglePlay,
            7 => Command::Pause,
            8 | 9 => Command::Next,
            10 => Command::Previous,
            11 => Command::SeekTo(Duration::from_millis(random(1_500))),
            12 => Command::SeekBy(random(5) as i32 - 2),
            13 => Command::SetShuffle(random(2) == 0),
            14 => Command::SetRepeat([Repeat::Off, Repeat::All, Repeat::One][random(3) as usize]),
            _ => Command::SetVolume(random(100) as f32 / 100.0),
        });
        if random(4) == 0 {
            b.probe.try_pull(random(20_000) as usize, Duration::from_millis(30));
        }
    }
    b.send(Command::SetVolume(1.0));
    b.send(Command::SetRepeat(Repeat::Off));
    b.send(Command::PlaySong(SongId(33)));
    b.song(33);
    b.until("playing", |p, _| p.state == PlayState::Playing);
    let heard = b.heard(RATE as usize / 2);
    assert_eq!(heard.last().unwrap().0, 33);
}
