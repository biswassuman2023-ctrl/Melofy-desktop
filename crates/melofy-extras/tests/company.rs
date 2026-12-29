//! Discord, Last.fm and listening together, with pretended others on this computer.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use melofy_api::*;
use melofy_extras::relay::Relay;
use melofy_extras::{Company, Open, Outside, Pipe, Places};
use melofy_net::HttpClient;
use serde_json::{Value, json};

/// A library that knows songs only by their lasting names, each Melofy with numbers of its own.
#[derive(Default)]
struct Names(Mutex<Vec<String>>);

impl Library for Names {
    fn albums(&self, _: &str, _: Sort) -> Arc<[AlbumId]> {
        Arc::from([])
    }
    fn songs(&self, _: &str, _: Sort) -> Arc<[SongId]> {
        Arc::from([])
    }
    fn artists(&self, _: &str) -> Arc<[ArtistId]> {
        Arc::from([])
    }
    fn playlists(&self, _: &str) -> Arc<[PlaylistId]> {
        Arc::from([])
    }
    fn album(&self, _: AlbumId) -> Option<Album> {
        None
    }
    fn song(&self, id: SongId) -> Option<Song> {
        let name = self.lasting_name(id)?;
        let parts: Vec<&str> = name.split('\t').collect();
        Some(Song {
            id,
            title: parts[1].into(),
            artist: parts[2].into(),
            album: AlbumId(0),
            album_title: parts[3].into(),
            track: 0,
            length: Duration::from_secs(parts[4].parse().unwrap()),
            playable: true,
        })
    }
    fn artist(&self, _: ArtistId) -> Option<Artist> {
        None
    }
    fn playlist(&self, _: PlaylistId) -> Option<Playlist> {
        None
    }
    fn album_songs(&self, _: AlbumId) -> Arc<[SongId]> {
        Arc::from([])
    }
    fn playlist_songs(&self, _: PlaylistId) -> Arc<[SongId]> {
        Arc::from([])
    }
    fn artist_albums(&self, _: ArtistId) -> Arc<[AlbumId]> {
        Arc::from([])
    }
    fn cover(&self, _: AlbumId, _: u32) -> Option<Cover> {
        None
    }
    fn lyrics(&self, _: SongId) -> Option<Arc<Lyrics>> {
        None
    }
    fn file(&self, _: SongId) -> Option<std::path::PathBuf> {
        None
    }
    fn lasting_name(&self, id: SongId) -> Option<String> {
        self.0.lock().unwrap().get((id.0 & !ONLINE) as usize).cloned()
    }
    fn song_named(&self, name: &str) -> Option<SongId> {
        let mut all = self.0.lock().unwrap();
        let at = all.iter().position(|known| known == name).unwrap_or_else(|| {
            all.push(name.into());
            all.len() - 1
        });
        Some(SongId(at as u32 | ONLINE))
    }
}

fn name(title: &str, seconds: u32) -> String {
    format!("song:{title}\t{title}\tSomebody - Topic\tAlbum\t{seconds}\tcover:https://i.ytimg.com/{title}.jpg\t")
}

/// A player without sound.
struct Deck {
    library: Arc<Names>,
    player: Mutex<Arc<PlayerSnapshot>>,
    queue: Mutex<Arc<QueueSnapshot>>,
    seeks: Mutex<u32>,
    notify: Mutex<Vec<Box<dyn Fn() + Send + Sync>>>,
}

impl Deck {
    fn new(library: Arc<Names>) -> Arc<Self> {
        let position = PositionRef { position: Duration::ZERO, at: Instant::now(), running: false, speed: 1.0 };
        let player = PlayerSnapshot {
            version: 0,
            state: PlayState::Idle,
            song: None,
            position,
            volume: 1.0,
            shuffle: false,
            repeat: Repeat::Off,
            notice: None,
            sleep: None,
        };
        Arc::new(Self {
            library,
            player: Mutex::new(Arc::new(player)),
            queue: Mutex::default(),
            seeks: Mutex::default(),
            notify: Mutex::default(),
        })
    }

    fn change(&self, state: PlayState, song: Option<Song>, position: Duration) {
        {
            let mut player = self.player.lock().unwrap();
            let running = state == PlayState::Playing;
            let position = PositionRef { position, at: Instant::now(), running, speed: 1.0 };
            *player = Arc::new(PlayerSnapshot { state, song, position, ..(**player).clone() });
        }
        self.notify.lock().unwrap().iter().for_each(|notify| notify());
    }

    fn set_queue(&self, songs: &[SongId]) {
        let entry =
            |(at, song): (usize, &SongId)| QueueEntry { id: EntryId(at as u64), song: *song, origin: Origin::User };
        let upcoming = songs.iter().enumerate().map(entry).collect();
        *self.queue.lock().unwrap() = Arc::new(QueueSnapshot { version: 0, current: None, upcoming });
    }

    fn upcoming(&self) -> Vec<String> {
        let queue = self.queue.lock().unwrap().clone();
        queue.upcoming.iter().map(|entry| self.library.song(entry.song).unwrap().title.to_string()).collect()
    }

    fn title(&self) -> String {
        self.player().song.as_ref().map_or_else(String::new, |song| song.title.to_string())
    }

    fn play(&self, songs: &[&str]) {
        self.send(Command::PlaySongs(songs.iter().map(|name| self.library.song_named(name).unwrap()).collect()));
    }
}

impl Player for Deck {
    fn send(&self, command: Command) {
        let now = self.player();
        let (state, song, at) = (now.state, now.song.clone(), now.position.now());
        match command {
            Command::PlaySongs(songs) => {
                self.set_queue(&songs[1..]);
                self.change(PlayState::Playing, self.library.song(songs[0]), Duration::ZERO);
            }
            Command::QueueSongs { songs, .. } => {
                let mut all: Vec<_> = self.queue().upcoming.iter().map(|entry| entry.song).collect();
                all.extend(songs.iter());
                self.set_queue(&all);
                self.change(state, song, at);
            }
            Command::ClearUpcoming => self.set_queue(&[]),
            Command::Play => self.change(PlayState::Playing, song, at),
            Command::Pause => self.change(PlayState::Paused, song, at),
            Command::SeekTo(to) => {
                *self.seeks.lock().unwrap() += 1;
                self.change(state, song, to);
            }
            Command::SetShuffle(_) | Command::SetRepeat(_) => {}
            other => panic!("{other:?}"),
        }
    }
    fn player(&self) -> Arc<PlayerSnapshot> {
        self.player.lock().unwrap().clone()
    }
    fn queue(&self) -> Arc<QueueSnapshot> {
        self.queue.lock().unwrap().clone()
    }
    fn on_change(&self, notify: Box<dyn Fn() + Send + Sync>) {
        self.notify.lock().unwrap().push(notify);
    }
}

fn until(what: &str, test: impl Fn() -> bool) {
    let begin = Instant::now();
    while !test() {
        assert!(begin.elapsed() < Duration::from_secs(12), "{what}");
        thread::sleep(Duration::from_millis(5));
    }
}

struct Melofy {
    deck: Arc<Deck>,
    company: Company,
}

fn melofy(outside: Outside, vault: Arc<dyn Vault>, waiting: Option<std::path::PathBuf>) -> Melofy {
    let library = Arc::new(Names::default());
    let deck = Deck::new(library.clone());
    let company = Company::new(deck.clone(), library, HttpClient::new(), vault, waiting, Arc::new(|_| true), outside);
    Melofy { deck, company }
}

fn plain() -> Melofy {
    melofy(Outside::default(), Arc::new(MemoryVault::default()), None)
}

// ---- Listening together ----------------------------------------------------------------------

#[test]
fn guests_hear_what_the_host_plays() {
    let relay = Relay::start("127.0.0.1:0").unwrap();
    let server = format!("http://{}", relay.address());
    let (host, guest) = (plain(), plain());
    // The numbers of the two are not the same.
    guest.deck.library.song_named(&name("Something else", 9));
    let (one, two, three) = (name("One", 200), name("Two", 180), name("Three", 170));
    host.deck.play(&[&one, &two]);
    host.deck.send(Command::SeekTo(Duration::from_secs(60)));
    host.company.start_together(&server, " Dana ");
    until("the room", || host.company.together().stage == TogetherStage::Host);
    let invitation = host.company.together().invitation;
    guest.company.join_together(&format!("Come: {invitation}"), "Kim");
    until("the same song", || guest.deck.title() == "One");
    until("the same place", || guest.deck.player().position.now() > Duration::from_secs(59));
    let apart = guest.deck.player().position.now().abs_diff(host.deck.player().position.now());
    assert!(apart < Duration::from_millis(1_300), "{apart:?}");
    assert_eq!(guest.deck.upcoming(), ["Two"]);
    until("both names", || host.company.together().people == ["Dana", "Kim"]);
    assert_eq!(guest.company.together().people, ["Dana", "Kim"]);

    // A guest adds a song, and it comes back to everybody.
    let song = guest.deck.library.song_named(&three).unwrap();
    assert!(guest.company.ask_host(&[song]) && !host.company.ask_host(&[song]));
    until("the new song", || host.deck.upcoming() == ["Two", "Three"] && guest.deck.upcoming() == ["Two", "Three"]);
    until("the message", || host.company.together().news.1 == "Kim added Three.");

    host.deck.send(Command::Pause);
    until("the pause", || guest.deck.player().state == PlayState::Paused);
    host.deck.send(Command::Play);
    until("going on", || guest.deck.player().state == PlayState::Playing);
    let jumps = *guest.deck.seeks.lock().unwrap();
    host.deck.send(Command::SeekTo(Duration::from_secs(120)));
    until("the jump", || guest.deck.player().position.now() > Duration::from_secs(119));
    assert_eq!(*guest.deck.seeks.lock().unwrap(), jumps + 1);
    // Who pauses for themselves is left alone, also when the host's queue changes.
    guest.deck.send(Command::Pause);
    host.deck.send(Command::QueueSongs { songs: [host.deck.library.song_named(&one).unwrap()].into(), next: false });
    until("the queue", || guest.deck.upcoming().len() == 3);
    assert_eq!(guest.deck.player().state, PlayState::Paused);
    host.deck.play(&[&three]);
    until("the next song", || guest.deck.title() == "Three" && guest.deck.player().state == PlayState::Playing);

    host.company.leave_together();
    until("the end", || guest.company.together().stage == TogetherStage::Alone);
    assert_eq!(guest.company.together().problem, Some(Problem::NotFound));
    assert_eq!(guest.deck.player().state, PlayState::Playing, "the music goes on");
}

#[test]
fn a_room_on_this_computer_needs_no_server() {
    let (host, guest) = (plain(), plain());
    host.deck.play(&[&name("One", 200)]);
    host.company.start_together("", "Dana");
    until("the room", || host.company.together().stage == TogetherStage::Host);
    guest.company.join_together(&host.company.together().invitation, "Kim");
    until("the song", || guest.deck.title() == "One");
    guest.company.leave_together();
    until("one less", || host.company.together().people == ["Dana"]);
    guest.company.join_together("ABC234", "Kim");
    until("no address", || guest.company.together().problem == Some(Problem::Unsupported));
}

// ---- Discord ---------------------------------------------------------------------------------

/// Reads what Melofy sends and answers like Discord.
fn discord(mut stream: TcpStream, seen: &Sender<Value>) {
    let mut asked = false;
    loop {
        let mut head = [0; 8];
        if stream.read_exact(&mut head).is_err() {
            let _ = seen.send(json!("gone"));
            return;
        }
        let mut text = vec![0; u32::from_le_bytes(head[4..].try_into().unwrap()) as usize];
        stream.read_exact(&mut text).unwrap();
        let value: Value = serde_json::from_slice(&text).unwrap();
        let reply = |stream: &mut TcpStream, kind: u32, value: Value| {
            let text = value.to_string();
            let head = [kind.to_le_bytes(), (text.len() as u32).to_le_bytes()].concat();
            stream.write_all(&[&head, text.as_bytes()].concat()).unwrap();
        };
        match head[0] {
            0 if value["client_id"] == "999999999999999999" => {
                return reply(&mut stream, 2, json!({ "code": 4000, "message": "Invalid Client ID" }));
            }
            0 => reply(&mut stream, 1, json!({ "cmd": "DISPATCH", "evt": "READY" })),
            4 => assert_eq!(value["ping"], 1),
            1 => {
                if !std::mem::replace(&mut asked, true) {
                    reply(&mut stream, 3, json!({ "ping": 1 }));
                }
                reply(&mut stream, 1, json!({ "cmd": "SET_ACTIVITY", "nonce": value["nonce"] }));
                seen.send(value["args"]["activity"].clone()).unwrap();
            }
            other => panic!("{other}"),
        }
    }
}

fn with_discord() -> (Outside, Receiver<Value>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (send, seen) = channel();
    thread::spawn(move || listener.incoming().flatten().for_each(|stream| discord(stream, &send)));
    let open = move || -> Open {
        Box::new(move || TcpStream::connect(address).ok().map(|stream| Box::new(stream) as Box<dyn Pipe>))
    };
    (Outside { discord: Box::new(open), ..Outside::default() }, seen)
}

#[test]
fn discord_shows_the_song() {
    let (outside, seen) = with_discord();
    let it = melofy(outside, Arc::new(MemoryVault::default()), None);
    let on = |id: &str| Settings { discord: true, discord_application: id.into(), ..Settings::default() };
    let next = || seen.recv_timeout(Duration::from_secs(8)).unwrap();
    it.deck.play(&[&name("One", 200)]);
    it.company.configure(&on("no number"));
    assert_eq!(it.company.discord(), DiscordState::Off);
    it.company.configure(&on("123456789012345678"));
    let shown = next();
    assert_eq!((&shown["details"], &shown["state"], &shown["type"]), (&json!("One"), &json!("Somebody"), &json!(2)));
    assert_eq!(shown["assets"]["large_image"], "https://i.ytimg.com/One.jpg");
    let time = |name: &str| shown["timestamps"][name].as_u64().unwrap();
    assert_eq!(time("end") - time("start"), 200_000);
    until("connected", || it.company.discord() == DiscordState::Connected);
    // Many changes in a short time become one, and a pause shows nothing.
    let begin = Instant::now();
    it.deck.play(&[&name("Two", 100)]);
    it.deck.play(&[&name("Three", 100)]);
    it.deck.send(Command::Pause);
    assert_eq!(next(), Value::Null);
    assert!(begin.elapsed() > Duration::from_secs(3), "not more often than Discord likes");
    it.company.configure(&Settings::default());
    assert_eq!(next(), "gone");
    assert_eq!(it.company.discord(), DiscordState::Off);
    it.deck.send(Command::Play);
    it.company.configure(&on("999999999999999999"));
    until("a wrong ID", || it.company.discord() == DiscordState::WrongId);
}

// ---- Last.fm ---------------------------------------------------------------------------------

#[derive(Default)]
struct Service {
    calls: Vec<HashMap<String, String>>,
    asked: u32,
    down: bool,
    revoked: bool,
}

fn last_fm(service: Arc<Mutex<Service>>) -> Places {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/2.0/", listener.local_addr().unwrap());
    let answer = move |stream: TcpStream| -> Option<()> {
        let mut reader = BufReader::new(stream.try_clone().ok()?);
        loop {
            let mut length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).ok().filter(|n| *n > 0)?;
                if line.trim().is_empty() {
                    break;
                }
                if let Some(value) = line.to_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().ok()?;
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).ok()?;
            let form: HashMap<String, String> = url::form_urlencoded::parse(&body).into_owned().collect();
            let mut service = service.lock().unwrap();
            assert_eq!(form["api_sig"].len(), 32);
            let session = || assert_eq!(form["sk"], "lasting");
            let (status, answer) = match form["method"].as_str() {
                _ if service.down => (500, json!({})),
                "auth.getToken" => (200, json!({ "token": "t0ken" })),
                "auth.getSession" => {
                    service.asked += 1;
                    // The user takes a moment to decide.
                    if service.asked < 3 {
                        (403, json!({ "error": 14 }))
                    } else {
                        (200, json!({ "session": { "name": "dana", "key": "lasting" } }))
                    }
                }
                _ if service.revoked => (403, json!({ "error": 9 })),
                _ => {
                    session();
                    service.calls.push(form);
                    (200, json!({}))
                }
            };
            drop(service);
            let text = answer.to_string();
            write!(&stream, "HTTP/1.1 {status} -\r\nContent-Length: {}\r\n\r\n{text}", text.len()).ok()?;
        }
    };
    let answer = Arc::new(answer);
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let answer = answer.clone();
            thread::spawn(move || answer(stream));
        }
    });
    Places { service: address, pace: Duration::from_millis(20), ..Places::default() }
}

#[test]
fn songs_that_were_heard_are_told_to_last_fm() {
    let service = Arc::new(Mutex::new(Service::default()));
    let file = std::env::temp_dir().join(format!("melofy-scrobbles-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&file);
    let vault = Arc::new(MemoryVault::default());
    let start = || {
        let outside = Outside { last_fm: last_fm(service.clone()), ..Outside::default() };
        melofy(outside, vault.clone(), Some(file.clone()))
    };
    let it = start();
    let account = it.company.last_fm();
    account.set_key("short", "short");
    assert_eq!(account.account_state().problem, Some(Problem::Unsupported));
    account.set_key(&"a1".repeat(16), &"b2".repeat(16));
    account.sign_in();
    until("signed in", || account.account_state().stage == AccountStage::SignedIn);
    assert_eq!(account.account_state().name, "dana");

    let calls = |method: &str| -> Vec<HashMap<String, String>> {
        let service = service.lock().unwrap();
        service.calls.iter().filter(|call| call["method"] == method).cloned().collect()
    };
    // Four minutes and half of a song would be too long for a test: this one has half a second.
    it.deck.play(&[&name("Too short", 20)]);
    until("the announcement", || calls("track.updateNowPlaying").len() == 1);
    assert_eq!(calls("track.updateNowPlaying")[0]["artist"], "Somebody");
    let half = |title: &str| {
        let song = Song {
            length: Duration::from_millis(30_600),
            ..it.deck.library.song(it.deck.library.song_named(&name(title, 31)).unwrap()).unwrap()
        };
        it.deck.change(PlayState::Playing, Some(song), Duration::ZERO);
    };
    half("Half");
    until("announced", || calls("track.updateNowPlaying").len() == 2);
    thread::sleep(Duration::from_millis(300));
    assert!(calls("track.scrobble").is_empty(), "not after a moment");
    let begin = Instant::now();
    while calls("track.scrobble").is_empty() {
        assert!(begin.elapsed() < Duration::from_secs(20));
        thread::sleep(Duration::from_millis(20));
    }
    assert!(begin.elapsed() > Duration::from_secs(14), "half of the song: {:?}", begin.elapsed());
    let told = &calls("track.scrobble")[0];
    assert_eq!((&*told["track[0]"], &*told["album[0]"], &*told["duration[0]"]), ("Half", "Album", "30"));

    // The user takes the permission back at Last.fm.
    service.lock().unwrap().revoked = true;
    it.deck.play(&[&name("Next", 200)]);
    until("signed out", || account.account_state().stage == AccountStage::SignedOut);
}

/// Needs `node tools/pretend-discord.js`, or Discord with an application ID that it knows.
#[test]
#[ignore = "needs a program that answers on the pipe of Discord"]
fn discord_answers_on_a_real_pipe() {
    let it = plain();
    it.deck.play(&[&name("One", 200)]);
    it.company.configure(&Settings {
        discord: true,
        discord_application: "123456789012345678".into(),
        ..Settings::default()
    });
    until("connected", || it.company.discord() == DiscordState::Connected);
    it.company.configure(&Settings::default());
    until("away", || it.company.discord() == DiscordState::Off);
}
