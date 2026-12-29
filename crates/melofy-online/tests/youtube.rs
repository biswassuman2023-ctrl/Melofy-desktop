//! Real playlists of YouTube Music, from the search to the last sample, as the window plays them.
//! The sound goes into memory, as fast as it arrives.
//!
//! `cargo test -p melofy-online --test youtube -- --ignored --nocapture`

use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use melofy_api::*;
use melofy_core::Session;
use melofy_demo::DemoLibrary;
use melofy_engine::{Config, MemoryOutput, MemoryProbe};
use melofy_net::HttpClient;
use melofy_online::OnlineLibrary;

const RATE: u64 = 48_000;
/// Both mean that YouTube wants something from this visitor that Melofy does not have.
const STOPS: [Problem; 2] = [Problem::Busy, Problem::Withheld];

struct Room {
    library: Arc<OnlineLibrary>,
    session: Session,
    probe: MemoryProbe,
    /// Every message the window would show.
    notices: Vec<Notice>,
}

impl Room {
    fn new() -> Self {
        let library = Arc::new(service());
        let (output, probe) = MemoryOutput::new(RATE as u32);
        let session =
            Session::with(library.clone(), library.resolve(), Box::new(output), Config::default(), 1.0).unwrap();
        Self { library, session, probe, notices: Vec::new() }
    }

    /// YouTube sometimes gives a visitor only the first megabyte of every file. Then no song can be
    /// tested, but what Melofy makes of it can: it stops, says why, and keeps the queue.
    fn refused(&self) -> bool {
        let player = self.session.player();
        let refused = self.notices.last().is_some_and(|notice| STOPS.contains(&notice.problem));
        if refused {
            assert_eq!(player.state, PlayState::Idle);
            assert!(!self.session.queue().upcoming.is_empty());
            println!("REFUSED by YouTube: {:?}", self.notices.last());
        }
        refused
    }

    /// Hears `seconds` of the song and returns the loudest sample.
    fn hear(&mut self, seconds: f64) -> f32 {
        let (mut left, mut loudest) = ((seconds * RATE as f64) as usize, 0.0f32);
        let mut heard = Instant::now();
        while left > 0 {
            if let Some(piece) = self.probe.try_pull(960.min(left), Duration::from_millis(50)) {
                left -= piece.len() / 2;
                loudest = piece.iter().fold(loudest, |most, sample| most.max(sample.abs()));
                heard = Instant::now();
            }
            self.watch();
            if self.notices.last().is_some_and(|notice| STOPS.contains(&notice.problem)) {
                return loudest;
            }
            assert!(heard.elapsed() < Duration::from_secs(20), "silence: {:?}", self.session.player());
        }
        loudest
    }

    fn watch(&mut self) {
        if let Some(notice) = &self.session.player().notice
            && self.notices.last().is_none_or(|last| last.serial != notice.serial)
        {
            println!("  message: {notice:?}");
            self.notices.push(notice.clone());
        }
    }

    fn until(&mut self, what: &str, test: impl Fn(&PlayerSnapshot) -> bool) -> Duration {
        let begin = Instant::now();
        while !test(&self.session.player()) && self.notices.last().is_none_or(|last| !STOPS.contains(&last.problem)) {
            assert!(begin.elapsed() < Duration::from_secs(20), "{what}: {:?}", self.session.player());
            self.probe.try_pull(240, Duration::from_millis(2));
            self.watch();
        }
        begin.elapsed()
    }

    fn now(&self) -> (Option<SongId>, String, Duration) {
        let player = self.session.player();
        let song = player.song.as_ref();
        (
            song.map(|s| s.id),
            song.map_or(String::new(), |s| format!("{}, {}", s.title, s.artist)),
            player.position.now(),
        )
    }

    /// Plays the first list with at least this many songs that a search finds.
    fn start(&mut self, text: &str, songs: usize) {
        // A playlist can have thousands of songs, so it is not waited for until its end.
        let ready = |player: &Self, list: PlaylistId| {
            let begin = Instant::now();
            player.library.playlist_songs(list);
            while player.library.state(list) == ListState::Loading && player.library.playlist_songs(list).len() < songs
            {
                assert!(begin.elapsed() < Duration::from_secs(20), "no answer for {text}, {list:?}");
                thread::sleep(Duration::from_millis(5));
            }
        };
        let found = self.library.find(text);
        ready(self, found);
        let lists = self.library.lists(found);
        let list = lists.iter().copied().find(|list| {
            ready(self, *list);
            self.library.playlist_songs(*list).len() >= songs
        });
        let list = list.expect("a list that is long enough");
        self.session.send(Command::PlayPlaylist { playlist: list, from: None });
        let wait = self.until("the first song", |p| p.position.running);
        println!("{text}: {} songs, first sound after {wait:.0?}", self.library.playlist_songs(list).len());
    }
}

/// Whole songs, each joined to the next, without anybody touching anything.
fn straight(text: &str) {
    let mut player = Room::new();
    player.start(text, 12);
    let begin = Instant::now();
    let mut heard = 0;
    while heard < 12 && begin.elapsed() < Duration::from_secs(40) {
        let (song, title, _) = player.now();
        let started = Instant::now();
        let mut seconds = 0;
        while player.now().0 == song {
            let loudest = player.hear(1.0);
            if player.refused() {
                return;
            }
            assert!(loudest > 0.0 || !(5..=60).contains(&seconds), "{title} is silent at {seconds} s");
            seconds += 1;
            assert!(seconds < 1_200, "{title} does not end");
        }
        println!("  {title}: {seconds} s of music in {:.1?}", started.elapsed());
        heard += 1;
    }
    println!("{text}: {heard} whole songs, {} messages", player.notices.len());
    assert!(heard >= 4 && player.notices.is_empty(), "{:?}", player.notices);
}

#[test]
#[ignore = "needs the internet and the real service"]
fn a_playlist_from_song_to_song() {
    straight("top hits");
}

#[test]
#[ignore = "needs the internet and the real service"]
fn a_hindi_playlist_from_song_to_song() {
    straight("bollywood romantic hits playlist");
}

/// Jumps to the middle and to the end of every song, and lets the end run into the next one.
#[test]
#[ignore = "needs the internet and the real service"]
fn many_songs_with_jumps_and_skips() {
    let (mut songs, mut slowest, mut messages) = (0, Duration::ZERO, Vec::new());
    for text in ["k-pop hits", "latin hits", "arabic hits", "classical piano", "lofi beats"] {
        let mut player = Room::new();
        player.start(text, 8);
        for turn in 0..8 {
            let (song, title, _) = player.now();
            assert!(player.hear(3.0) >= 0.0);
            let length = player.session.player().song.as_ref().map_or(Duration::ZERO, |s| s.length);
            assert!(length > Duration::from_secs(20), "{title}: {length:?}");
            for place in [length / 2, length.saturating_sub(Duration::from_secs(4))] {
                player.session.send(Command::SeekTo(place));
                let near = move |p: &PlayerSnapshot| p.position.running && p.position.now() >= place;
                slowest = slowest.max(player.until("a jump", near));
                player.hear(1.0);
                if player.refused() {
                    return println!("{songs} songs before that, slowest jump {slowest:.0?}");
                }
            }
            if turn % 3 == 2 {
                player.session.send(Command::Next);
            }
            player.until("the next song", |p| p.song.as_ref().map(|s| s.id) != song && p.position.running);
            songs += 1;
        }
        messages.append(&mut player.notices);
    }
    println!("{songs} songs, slowest jump {slowest:.0?}, {} messages", messages.len());
    let checks = messages.iter().filter(|notice| notice.problem == Problem::Busy).count();
    println!("bot check: {checks} times");
    // One song of a list may be blocked or need an account; the list goes on without it.
    assert!(checks == 0 && messages.len() <= 2, "{messages:?}");
}

/// Prints for each song whether there are lyrics, but nothing of the words. Asks one song after the
/// other, as the window does.
#[test]
#[ignore = "needs the internet and the real services"]
fn lyrics_for_songs_of_many_languages() {
    let room = Room::new();
    room.library.manage(LibraryCommand::OnlineLyrics(true));
    let mut count = [0; 5];
    for text in
        ["bollywood romantic hits", "pop hits 2024", "j-pop hits", "bengali hits", "arabic hits", "rock classics"]
    {
        let list = room.library.find_songs(text);
        let begin = Instant::now();
        while room.library.playlist_songs(list).is_empty() && begin.elapsed() < Duration::from_secs(15) {
            thread::sleep(Duration::from_millis(10));
        }
        for song in room.library.playlist_songs(list).iter().take(8) {
            let begin = Instant::now();
            let lyrics = room.library.lyrics(*song);
            let took = begin.elapsed().as_millis();
            let kind = match (&lyrics, room.library.lyrics_problem(*song)) {
                (Some(lyrics), _) if !lyrics.lines.is_empty() => lyrics.timing as usize + 1,
                (_, Some(_)) => 4,
                _ => 0,
            };
            count[kind] += 1;
            let about = room.library.song(*song).unwrap();
            let source = lyrics.map(|lyrics| lyrics.source.clone()).unwrap_or_default();
            let name = ["-", "text", "LINES", "WORDS", "FAILED"][kind];
            println!("{took:5} ms {name:6} {source:28} {} | {} | {:?}", about.title, about.artist, about.length);
        }
    }
    println!("none {}, text {}, lines {}, words {}, failed {}", count[0], count[1], count[2], count[3], count[4]);
    assert!(count[2] + count[3] >= 20 && count[4] == 0);
}

/// Without an account and without a history.
fn service() -> OnlineLibrary {
    let history = std::env::temp_dir().join("melofy-no-history");
    let browser = Arc::new(|_: &str| false);
    let vault = Arc::new(melofy_api::MemoryVault::default());
    OnlineLibrary::new(Arc::new(DemoLibrary::new(None)), HttpClient::new(), vault, history, browser).unwrap()
}

/// A table as from Exportify: known songs in several scripts, and one that nobody has written.
#[test]
#[ignore = "asks YouTube Music"]
fn a_table_from_spotify_becomes_a_playlist() {
    let data = std::env::temp_dir().join(format!("melofy-transfer-{}", std::process::id()));
    let folder = data.join("tables");
    std::fs::create_dir_all(&folder).unwrap();
    let songs = [
        ("Bohemian Rhapsody - Remastered 2011", "Queen", 354_320),
        ("Blinding Lights", "The Weeknd", 200_040),
        ("Tum Hi Ho", "Mithoon, Arijit Singh", 261_974),
        ("Shape of You", "Ed Sheeran", 233_712),
        ("Idol", "YOASOBI", 213_233),
        ("Bad Guy", "Billie Eilish", 194_088),
        ("Despacito", "Luis Fonsi, Daddy Yankee", 228_200),
        ("Kesariya", "Pritam, Arijit Singh, Amitabh Bhattacharya", 268_132),
        ("Smells Like Teen Spirit", "Nirvana", 301_920),
        ("Qwzx Unwritten Lighthouse 7731", "Nobody Of Note Xyq", 123_456),
    ];
    let rows = songs.map(|(title, artist, ms)| format!("\"{title}\",\"{artist}\",\"{ms}\"\r\n")).concat();
    let head = "\"Track Name\",\"Artist Name(s)\",\"Duration (ms)\"\r\n";
    std::fs::write(folder.join("Evening.csv"), format!("{head}{rows}")).unwrap();

    let browser = Arc::new(|_: &str| false);
    let vault = Arc::new(MemoryVault::default());
    let library = OnlineLibrary::new(Arc::new(DemoLibrary::new(None)), HttpClient::new(), vault, data.clone(), browser);
    let library = library.unwrap();
    let begin = Instant::now();
    library.manage(LibraryCommand::Transfer(folder));
    let online = library.online().unwrap();
    while online.transfer().running || begin.elapsed() < Duration::from_secs(1) {
        assert!(begin.elapsed() < Duration::from_secs(60), "{:?}", online.transfer());
        thread::sleep(Duration::from_millis(100));
    }
    let state = online.transfer();
    println!("{:?} {state:?}", begin.elapsed());
    let list = library.playlists("").iter().copied().find(|id| online.owner(*id) == Owner::Here).unwrap();
    let mut found = library.playlist_songs(list);
    while online.state(list) != ListState::Ready || found.len() < songs.len() - state.missing_count {
        assert!(begin.elapsed() < Duration::from_secs(60), "{:?}", online.state(list));
        thread::sleep(Duration::from_millis(100));
        found = library.playlist_songs(list);
    }
    for id in found.iter() {
        let song = library.song(*id).unwrap();
        println!("{} | {} | {:?}", song.title, song.artist, song.length);
    }
    let _ = std::fs::remove_dir_all(&data);
    assert_eq!(found.len() + state.missing_count, songs.len());
    assert!(found.len() >= 8);
    assert!(state.missing.iter().any(|(title, _)| title.starts_with("Qwzx")));
}
