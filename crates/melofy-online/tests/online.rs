//! The online library with session and engine, against a small server that answers in the form of
//! YouTube Music. Its songs are short pieces of a constant tone.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use melofy_api::*;
use melofy_core::Session;
use melofy_demo::DemoLibrary;
use melofy_engine::{Config, MemoryOutput, MemoryProbe};
use melofy_net::HttpClient;
use melofy_online::{Lrclib, OnlineLibrary, Own};
use melofy_providers::YouTubeMusic;
use serde_json::{Value, json};

const RATE: u32 = 48_000;
/// Half a second of sound.
const FRAMES: u32 = RATE / 2;

/// How often each path was asked for, with the video if one was named.
type Asked = Arc<Mutex<HashMap<String, usize>>>;

fn wav(frames: u32) -> Vec<u8> {
    let bytes = frames * 4;
    let mut w = b"RIFF".to_vec();
    w.extend((36 + bytes).to_le_bytes());
    w.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    w.extend(RATE.to_le_bytes());
    w.extend((RATE * 4).to_le_bytes());
    w.extend(b"\x04\0\x10\0data");
    w.extend(bytes.to_le_bytes());
    w.extend([0u8, 0x20].repeat(frames as usize * 2));
    w
}

fn row(video: &str) -> Value {
    let column =
        |text: &str| json!({ "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": text }] } } });
    let badge = json!([{ "musicInlineBadgeRenderer": { "icon": { "iconType": "MUSIC_EXPLICIT_BADGE" } } }]);
    json!({ "musicResponsiveListItemRenderer": {
        "flexColumns": [column(video), column("Somebody")], "playlistItemData": { "videoId": video },
        "badges": if video == "blue" { badge } else { json!([]) } } })
}

fn rows(videos: &[&str]) -> Value {
    json!({ "musicShelfRenderer": { "contents": videos.iter().map(|video| row(video)).collect::<Vec<_>>() } })
}

fn answer(method: &str, document: &Value, address: &str, count: usize) -> Value {
    let video = document["videoId"].as_str().unwrap_or_default();
    let mut answer = match (method, document["browseId"].as_str().unwrap_or(video)) {
        ("music/get_search_suggestions", _) if document["input"] == "lo" => json!({ "contents": [
            { "searchSuggestionRenderer": { "suggestion": { "runs": [{ "text": "low tide" }] } } }, row("one")] }),
        ("search", _) => rows(&["one", "two", "three"]),
        ("browse", "MPREsix") => rows(&["one", "gone", "two", "old", "three", "four"]),
        ("browse", "MPREblue") => rows(&["one", "blue", "two"]),
        ("browse", "MPREpart") => rows(&["part", "one", "two"]),
        ("browse", "MPREbot") => rows(&["bot", "one", "two"]),
        ("next", "timed" | "untimed" | "unknown") => {
            let tab = |id: &str| json!({ "tabRenderer": { "endpoint": { "browseEndpoint": { "browseId": id } } } });
            let mut row = row(video);
            row["musicResponsiveListItemRenderer"]["fixedColumns"] =
                json!([{ "musicResponsiveListItemFixedColumnRenderer": { "text": { "runs": [{ "text": "3:20" }] } } }]);
            let page = if video == "untimed" { "MPLYuntimed" } else { "FEother" };
            json!({ "musicShelfRenderer": { "contents": [row] }, "tabs": [tab("UPnext"), tab(page)] })
        }
        ("browse", "MPLYuntimed") => json!({ "musicDescriptionShelfRenderer": {
            "description": { "runs": [{ "text": "low tide\r\n\r\nhigh tide" }] },
            "footer": { "runs": [{ "text": "Source: Somebody" }] } } }),
        // The mix takes its time; the song itself must not wait for it.
        ("next", "slow") => {
            thread::sleep(Duration::from_millis(300));
            rows(&["slow", "one", "two"])
        }
        ("player", _) if document["context"]["client"]["visitorData"] != "visitor-1" => {
            json!({ "playabilityStatus": { "status": "LOGIN_REQUIRED", "reason": "confirm you're not a bot" } })
        }
        ("player", "bot") if count == 1 => {
            json!({ "playabilityStatus": { "status": "LOGIN_REQUIRED", "reason": "confirm you're not a bot" } })
        }
        ("player", "gone") => json!({ "playabilityStatus": { "status": "ERROR", "reason": "unavailable" } }),
        ("player", _) => json!({ "playabilityStatus": { "status": "OK" }, "streamingData": {
            "expiresInSeconds": "21540",
            "adaptiveFormats": [{ "itag": 251, "url": format!("{address}/audio/{video}?{count}"), "contentLength": "1" }] } }),
        _ => json!({}),
    };
    answer["responseContext"] = json!({ "visitorData": format!("visitor-{}", if method == "player" { 9 } else { 1 }) });
    answer
}

fn serve_one(mut stream: TcpStream, address: &str, asked: &Asked) -> Option<()> {
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).ok().filter(|n| *n > 0)?;
        let path = line.split(' ').nth(1)?.to_owned();
        let (mut length, mut range) = (0, None);
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).ok()?;
            let line = line.trim().to_ascii_lowercase();
            if let Some(value) = line.strip_prefix("content-length:") {
                length = value.trim().parse().ok()?;
            }
            if let Some((from, to)) = line.strip_prefix("range: bytes=").and_then(|r| r.split_once('-')) {
                range = Some((from.parse::<usize>().ok()?, to.parse::<usize>().ok()?));
            }
            if line.is_empty() {
                break;
            }
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).ok()?;
        let document: Value = serde_json::from_slice(&body).unwrap_or_default();
        let method = path.split('?').next()?.trim_start_matches("/v1/").to_owned();
        let count = |name: String| {
            let mut asked = asked.lock().unwrap();
            let count = asked.entry(name).or_default();
            *count += 1;
            *count
        };
        let (head, body) = if method == "/lrclib/search" {
            let title = path.split("track_name=").nth(1)?.split('&').next()?;
            let times = count(format!("lyrics {title}"));
            let hits = if title == "timed" {
                json!([{ "trackName": "Timed", "artistName": "Somebody", "duration": 201.0, "plainLyrics": "low tide",
                    "syncedLyrics": "[00:01.00] low tide\n[00:03.00] high tide", "hasWordSync": false }])
            } else {
                json!([])
            };
            let busy = title == "unknown" && times == 1;
            let head = if busy { "HTTP/1.1 503 X\r\nRetry-After: 0" } else { "HTTP/1.1 200 X" };
            (head.to_owned(), hits.to_string().into_bytes())
        } else if let Some(video) = method.strip_prefix("/audio/") {
            count(format!("audio {video}"));
            let long = video == "part";
            let far = range.is_some_and(|(from, _)| from > 2_000_000);
            let refused = far && long;
            // This address is refused, as if it had expired; the next one is good.
            if refused || video == "old" && path.ends_with("?1") {
                ("HTTP/1.1 403 X".to_owned(), Vec::new())
            } else {
                let (whole, (from, to)) = (wav(if long { 20 * RATE } else { FRAMES }), range?);
                let to = to.min(whole.len() - 1);
                let head = format!("HTTP/1.1 206 X\r\nContent-Range: bytes {from}-{to}/{}", whole.len());
                (head, whole[from..=to].to_vec())
            }
        } else {
            let count =
                count(format!("{method} {}", document["videoId"].as_str().unwrap_or_default()).trim().to_owned());
            ("HTTP/1.1 200 X".to_owned(), answer(&method, &document, address, count).to_string().into_bytes())
        };
        stream.write_all(format!("{head}\r\nContent-Length: {}\r\n\r\n", body.len()).as_bytes()).ok()?;
        stream.write_all(&body).ok()?;
    }
}

struct Bench {
    library: Arc<OnlineLibrary>,
    session: Session,
    probe: MemoryProbe,
    asked: Asked,
}

impl Bench {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let asked = Asked::default();
        let (log, base) = (asked.clone(), address.clone());
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (log, base) = (log.clone(), base.clone());
                thread::spawn(move || serve_one(stream, &base, &log));
            }
        });
        let client = HttpClient::new();
        let service = format!("{address}/v1");
        let music = YouTubeMusic::at(client.clone(), &service, &format!("{service}/player"));
        let lrclib = Lrclib::at(client.clone(), &format!("{address}/lrclib"));
        let demo = Arc::new(DemoLibrary::new(None));
        let library = Arc::new(OnlineLibrary::with(demo, client.clone(), music, lrclib, Own::nothing(client)).unwrap());
        let (output, probe) = MemoryOutput::new(RATE);
        let session =
            Session::with(library.clone(), library.resolve(), Box::new(output), Config::default(), 1.0).unwrap();
        Self { library, session, probe, asked }
    }

    fn until(&self, what: &str, test: impl Fn(&PlayerSnapshot, &QueueSnapshot) -> bool) -> Duration {
        let begin = Instant::now();
        loop {
            let (p, q) = (self.session.player(), self.session.queue());
            if test(&p, &q) {
                return begin.elapsed();
            }
            assert!(begin.elapsed() < Duration::from_secs(10), "{what}: {p:?} {q:?}");
            self.probe.try_pull(480, Duration::from_millis(1));
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn title(p: &PlayerSnapshot) -> &str {
        p.song.as_ref().map_or("", |song| &*song.title)
    }

    /// The names of the songs, in the order in which they become current, until nothing plays.
    fn listen(&self) -> Vec<String> {
        let heard = Mutex::new(Vec::<String>::new());
        self.until("the end", |p, _| {
            let mut heard = heard.lock().unwrap();
            if p.state == PlayState::Playing && heard.last().is_none_or(|last| last != Self::title(p)) {
                heard.push(Self::title(p).to_owned());
            }
            !heard.is_empty() && p.state == PlayState::Idle
        });
        heard.into_inner().unwrap()
    }

    fn songs(&self, list: PlaylistId) -> Arc<[SongId]> {
        self.until("the list", |_, _| {
            self.library.playlist_songs(list);
            self.library.state(list) != ListState::Loading
        });
        self.library.playlist_songs(list)
    }

    fn album(&self, page: &str) -> PlaylistId {
        // As the window gets it: from a row of another list.
        self.library.known_list(&format!("album:{page}"), page)
    }

    fn count(&self, name: &str) -> usize {
        self.asked.lock().unwrap().get(name).copied().unwrap_or(0)
    }
}

#[test]
fn a_search_finds_songs_and_the_library_stays_itself() {
    let b = Bench::new();
    let found = b.library.find("one");
    assert!(b.library.playlist_songs(found).is_empty(), "nothing waits for the network");
    let songs = b.songs(found);
    assert_eq!(songs.len(), 3);
    assert_eq!(b.library.find("one"), found);
    let song = b.library.song(songs[0]).unwrap();
    assert_eq!((&*song.title, &*song.artist, song.id.is_online()), ("one", "Somebody", true));
    assert!(b.library.album(song.album).is_some() && b.library.is_search(found));
    let local = b.library.songs("", Sort::Title);
    assert!(!local.is_empty() && local.iter().all(|id| !id.is_online()));
    assert_eq!(b.count("search"), 1);
}

#[test]
fn a_list_plays_before_it_was_opened_and_passes_over_what_is_missing() {
    let b = Bench::new();
    b.session.send(Command::PlayPlaylist { playlist: b.album("MPREsix"), from: None });
    assert_eq!(b.listen(), ["one", "two", "old", "three", "four"]);
    let notice = b.session.player().notice.clone().unwrap();
    assert_eq!((notice.problem, notice.song.as_deref()), (Problem::NotFound, Some("gone")));
    // The refused address was replaced by a new one, once.
    assert_eq!(b.count("player old"), 2);
    // The songs state no length; the file does.
    assert_eq!(b.session.player().song.as_ref().unwrap().length, Duration::from_millis(500));
}

#[test]
fn a_list_can_begin_in_the_middle() {
    let b = Bench::new();
    let list = b.album("MPREsix");
    b.songs(list);
    b.session.send(Command::PlayPlaylist { playlist: list, from: Some(4) });
    assert_eq!(b.listen(), ["three", "four"]);
}

#[test]
fn a_song_plays_at_once_and_its_mix_follows() {
    let b = Bench::new();
    let song = b.library.known_song("slow");
    b.session.send(Command::PlayRadio(song));
    let time = b.until("the song", |p, _| p.state == PlayState::Playing);
    assert!(b.library.playlist_songs(b.library.radio(song).unwrap()).is_empty(), "waited for the mix: {time:?}");
    assert_eq!(b.listen(), ["slow", "one", "two"]);
}

#[test]
fn a_check_for_robots_stops_everything_and_keeps_the_queue() {
    let b = Bench::new();
    b.session.send(Command::PlayPlaylist { playlist: b.album("MPREbot"), from: None });
    b.until("a notice", |p, _| p.notice.is_some());
    let player = b.session.player();
    assert_eq!((player.notice.as_ref().unwrap().problem, player.state), (Problem::Busy, PlayState::Idle));
    assert_eq!((Bench::title(&player), b.session.queue().upcoming.len()), ("bot", 2));
    // Pressing play again soon does not even ask. The next song may have been asked for together
    // with the first.
    thread::sleep(Duration::from_millis(200));
    let asked = || (b.count("player bot"), b.count("player one"), b.count("player two"));
    let before = asked();
    b.session.send(Command::Play);
    b.until("another notice", |p, _| p.notice.as_ref().unwrap().serial > 1);
    thread::sleep(Duration::from_millis(100));
    assert_eq!((asked(), before.0, before.2), (before, 1, 0));
}

/// YouTube sometimes gives only the beginning of every file. That is its decision about this
/// visitor, so nothing is tried against it: playback stops, and the queue waits.
#[test]
fn a_service_that_keeps_back_the_rest_of_a_song_is_left_alone() {
    for wait in [0, 5, 50, 300] {
        let b = Bench::new();
        b.session.send(Command::PlayPlaylist { playlist: b.album("MPREpart"), from: None });
        b.until("the song", |p, _| p.position.running && p.position.now() > Duration::from_millis(500));
        thread::sleep(Duration::from_millis(wait));
        b.session.send(Command::SeekTo(Duration::from_secs(16)));
        b.until("the end", |p, _| p.state == PlayState::Idle);
        let notice = b.session.player().notice.clone().unwrap();
        assert_eq!((notice.problem, notice.song.as_deref()), (Problem::Withheld, Some("part")));
        assert_eq!(b.session.queue().upcoming.len(), 2, "the queue stays");
        assert_eq!(b.count("player part"), 2, "the address was renewed once, as it could have run out");
        // Nobody asks again during the pause, whatever is pressed.
        let asked = b.count("player one") + b.count("player two");
        b.session.send(Command::Next);
        thread::sleep(Duration::from_millis(200));
        assert_eq!(b.count("player one") + b.count("player two"), asked);
        assert_ne!(b.session.player().state, PlayState::Playing);
        // The reason stays the true one: no word of a pause that would help.
        b.session.send(Command::Play);
        b.until("another notice", |p, _| p.notice.as_ref().unwrap().serial > notice.serial);
        assert_eq!(b.session.player().notice.as_ref().unwrap().problem, Problem::Withheld);
    }
}

#[test]
fn suggestions_are_searches_that_can_be_opened() {
    let b = Bench::new();
    let online = b.library.online().unwrap();
    let list = online.suggestions("lo");
    let begin = Instant::now();
    while online.lists(list).is_empty() && begin.elapsed() < Duration::from_secs(5) {
        thread::sleep(Duration::from_millis(5));
    }
    let found = online.lists(list);
    assert_eq!(found.len(), 1);
    assert_eq!(&*b.library.playlist(found[0]).unwrap().title, "low tide");
    assert_eq!(found[0], online.find("low tide"));
    assert_eq!(b.library.playlist_songs(list).len(), 1, "the song that is meant");
    assert_eq!(online.state(list), ListState::Ready);
}

#[test]
fn explicit_songs_can_be_hidden_and_come_back() {
    let b = Bench::new();
    let list = b.album("MPREblue");
    let titles = || {
        let songs = b.library.playlist_songs(list);
        songs.iter().filter_map(|id| b.library.song(*id)).map(|song| song.title.to_string()).collect::<Vec<_>>()
    };
    let begin = Instant::now();
    while titles().len() < 3 && begin.elapsed() < Duration::from_secs(5) {
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(titles(), ["one", "blue", "two"]);
    b.library.manage(LibraryCommand::HideExplicit(true));
    assert_eq!(titles(), ["one", "two"]);
    b.library.manage(LibraryCommand::HideExplicit(false));
    assert_eq!(titles().len(), 3);
}

#[test]
fn lyrics_come_from_the_open_collection_first() {
    let b = Bench::new();
    let named = |name: &str| b.library.song_named(&format!("song:{name}\t{name}\tSomebody\t\t\t\t")).unwrap();
    let timed = named("timed");
    assert_eq!(b.library.lyrics(timed), None, "nobody has allowed it yet");
    assert_eq!(b.count("lyrics timed"), 0);
    b.library.manage(LibraryCommand::OnlineLyrics(true));
    let lyrics = b.library.lyrics(timed).unwrap();
    assert_eq!((lyrics.timing, lyrics.lines.len(), &*lyrics.source), (Timing::Line, 2, "LRCLIB"));
    // The row named no length, so the service was asked for it once.
    assert_eq!((b.library.song(timed).unwrap().length, b.count("next timed")), (Duration::from_secs(200), 1));
    b.library.lyrics(timed).unwrap();
    assert_eq!(b.count("lyrics timed"), 1, "remembered");

    let lyrics = b.library.lyrics(named("untimed")).unwrap();
    assert_eq!((lyrics.timing, &*lyrics.source), (Timing::None, "YouTube Music, Somebody"));
    assert_eq!(lyrics.lines.iter().map(|line| &*line.text).collect::<Vec<_>>(), ["low tide", "", "high tide"]);

    // Refused once, then nobody knows any.
    let unknown = named("unknown");
    assert_eq!((b.library.lyrics(unknown), b.library.lyrics_problem(unknown)), (None, Some(Problem::Busy)));
    assert_eq!((b.library.lyrics(unknown), b.library.lyrics_problem(unknown)), (None, None));
    // A local song has its own.
    let local = b.library.songs("", Sort::Title);
    let own = local.iter().find_map(|id| b.library.lyrics(*id)).unwrap();
    assert!(own.source.is_empty());
}

#[test]
fn an_online_song_is_known_again_after_a_restart() {
    let (first, second) = (Bench::new(), Bench::new());
    let list = first.album("MPREblue");
    let begin = Instant::now();
    while first.library.playlist_songs(list).is_empty() && begin.elapsed() < Duration::from_secs(5) {
        thread::sleep(Duration::from_millis(5));
    }
    let song = first.library.playlist_songs(list)[1];
    let name = first.library.lasting_name(song).unwrap();
    assert!(!name.contains('\n'));
    // The other library has never asked for anything.
    let again = second.library.song_named(&name).unwrap();
    let (old, new) = (first.library.song(song).unwrap(), second.library.song(again).unwrap());
    assert_eq!((&new.title, &new.artist, new.length), (&old.title, &old.artist, old.length));
    assert_eq!(second.library.lasting_name(again).unwrap(), name);
    assert!(second.library.song_named("song:x").is_none());
}

#[test]
fn a_service_out_of_reach_says_so() {
    let client = HttpClient::new();
    // Nothing listens there.
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let service = format!("http://127.0.0.1:{port}/v1");
    let music = YouTubeMusic::at(client.clone(), &service, &service);
    let lrclib = Lrclib::at(client.clone(), &service);
    let library =
        OnlineLibrary::with(Arc::new(DemoLibrary::new(None)), client.clone(), music, lrclib, Own::nothing(client))
            .unwrap();
    let home = library.home();
    let begin = Instant::now();
    library.lists(home);
    while library.state(home) == ListState::Loading && begin.elapsed() < Duration::from_secs(20) {
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(library.state(home), ListState::Failed(Problem::Offline));
    library.manage(LibraryCommand::OnlineLyrics(true));
    let song = library.song_named("song:x\tLow Tide\tAnn\t\t200\t\t").unwrap();
    assert_eq!((library.lyrics(song), library.lyrics_problem(song)), (None, Some(Problem::Offline)));
}
