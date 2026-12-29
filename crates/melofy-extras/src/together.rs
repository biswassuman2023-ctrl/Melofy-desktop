//! Listening together: the host tells what plays, the guests play the same. Every Melofy takes the
//! music from YouTube Music itself; between them go only names and times.

use std::net::{Ipv4Addr, UdpSocket};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use melofy_api::{Command, Library, PlayState, Player, Problem, Repeat, SongId, TogetherStage, TogetherState};
use melofy_net::{Address, HttpClient, NetError};
use serde_json::{Value, json};
use url::Url;

use crate::relay::{Relay, plain_name};

const PORT: u16 = 47_600;
const MAX_ANSWER: usize = 128 * 1024;
/// Songs after the present one that the guests hear about.
const AHEAD: usize = 20;
/// The host says again where it is, so that small differences do not grow.
const TICK: Duration = Duration::from_secs(8);
/// A guest that is closer than this is left alone: every jump can be heard.
const CLOSE: Duration = Duration::from_millis(1_200);
/// A guest may be a little earlier at the end of a song.
const END: Duration = Duration::from_secs(6);
/// Tries after a lost connection, two seconds apart.
const TRIES: u32 = 10;

pub struct Together {
    player: Arc<dyn Player>,
    library: Arc<dyn Library>,
    client: HttpClient,
    told: Box<dyn Fn() + Send + Sync>,
    now: Mutex<Now>,
    news: Condvar,
}

#[derive(Default)]
struct Now {
    state: TogetherState,
    /// Another number ends the threads of the last room.
    turn: u64,
    room: Option<Room>,
    relay: Option<Relay>,
    /// Something of the player has changed that the guests should hear.
    changed: bool,
    messages: u64,
}

#[derive(Clone)]
struct Room {
    /// `http://192.168.1.5:47600/ABC234`
    address: String,
    token: String,
}

/// What the host tells about its music.
struct Scene {
    song: Option<SongId>,
    title: String,
    position: Duration,
    length: Duration,
    playing: bool,
    runs: bool,
    queue: Vec<SongId>,
}

/// The address of this computer in the home network. Nothing is sent for this.
fn own_address() -> Ipv4Addr {
    let ask = || {
        let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
        socket.connect("192.0.2.1:9").ok()?;
        match socket.local_addr().ok()?.ip() {
            std::net::IpAddr::V4(ip) if ip.is_private() => Some(ip),
            _ => None,
        }
    };
    ask().unwrap_or(Ipv4Addr::LOCALHOST)
}

fn reason(error: NetError) -> Problem {
    match error {
        NetError::Status(404) => Problem::NotFound,
        NetError::Status(403 | 409) => Problem::NotPermitted,
        NetError::Busy { .. } => Problem::Busy,
        NetError::BadAddress | NetError::Insecure => Problem::Unsupported,
        _ => Problem::Offline,
    }
}

/// An invitation without what somebody has pasted around it.
fn invitation(text: &str) -> Option<String> {
    let text = text.split_whitespace().find(|word| word.starts_with("http"))?;
    let url = Url::parse(text.trim_end_matches('/')).ok()?;
    let code = url.path_segments()?.next_back()?;
    (code.len() == 6 && code.bytes().all(|b| b.is_ascii_alphanumeric()) && url.query().is_none()).then(|| url.into())
}

impl Together {
    pub fn new(
        player: Arc<dyn Player>,
        library: Arc<dyn Library>,
        client: HttpClient,
        told: Box<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self { player, library, client, told, now: Mutex::default(), news: Condvar::new() }
    }

    fn now(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn state(&self) -> TogetherState {
        self.now().state.clone()
    }

    pub fn changed(&self) {
        let mut now = self.now();
        if now.state.stage == TogetherStage::Host {
            now.changed = true;
            self.news.notify_all();
        }
    }

    fn post(&self, address: &str, body: &Value) -> Result<Value, NetError> {
        let answer = self.client.post_json(&Address::new(address), body.to_string().as_bytes(), MAX_ANSWER)?;
        serde_json::from_slice(&answer.bytes).map_err(|_| NetError::Malformed)
    }

    /// Nobody is in a room with the new number yet.
    fn begin(self: &Arc<Self>) -> u64 {
        self.leave();
        let mut now = self.now();
        now.state = TogetherState { stage: TogetherStage::Connecting, ..TogetherState::default() };
        now.turn
    }

    fn in_background(self: &Arc<Self>, work: impl FnOnce(&Arc<Self>) + Send + 'static) {
        let together = self.clone();
        // Fails only when the computer has no room for one more thread.
        let _ = thread::Builder::new().name("melofy-together".into()).spawn(move || work(&together));
    }

    pub fn start(self: &Arc<Self>, server: &str, name: &str) {
        let (turn, server, name) = (self.begin(), server.trim().trim_end_matches('/').to_owned(), plain_name(name));
        (self.told)();
        self.in_background(move |all| {
            if let Err(problem) = all.open(turn, &server, &name) {
                all.fail(turn, problem);
            }
        });
    }

    fn open(self: &Arc<Self>, turn: u64, server: &str, name: &str) -> Result<(), Problem> {
        let (server, relay) = if server.is_empty() {
            let any = |port: u16| Relay::start(&format!("0.0.0.0:{port}"));
            let relay = any(PORT).or_else(|_| any(0)).map_err(|_| Problem::Unsupported)?;
            (format!("http://{}:{}", own_address(), relay.address().port()), Some(relay))
        } else {
            (server.to_owned(), None)
        };
        let answer = self.post(&format!("{server}/new"), &json!({ "name": name })).map_err(reason)?;
        let text = |name: &str| answer[name].as_str().map(str::to_owned).ok_or(Problem::Unsupported);
        let room = Room { address: format!("{server}/{}", text("code")?), token: text("token")? };
        self.enter(turn, room, relay, TogetherStage::Host, name);
        Ok(())
    }

    pub fn join(self: &Arc<Self>, text: &str, name: &str) {
        let (turn, address, name) = (self.begin(), invitation(text), plain_name(name));
        (self.told)();
        self.in_background(move |all| {
            let joined = address.ok_or(Problem::Unsupported).and_then(|address| {
                let answer = all.post(&format!("{address}/join"), &json!({ "name": name })).map_err(reason)?;
                let token = answer["token"].as_str().ok_or(Problem::Unsupported)?.to_owned();
                Ok(Room { address, token })
            });
            match joined {
                Ok(room) => all.enter(turn, room, None, TogetherStage::Guest, &name),
                Err(problem) => all.fail(turn, problem),
            }
        });
    }

    fn enter(self: &Arc<Self>, turn: u64, room: Room, relay: Option<Relay>, stage: TogetherStage, name: &str) {
        let mut now = self.now();
        if now.turn != turn {
            return;
        }
        now.state.stage = stage;
        now.state.invitation = room.address.clone();
        now.state.people = vec![name.into()];
        (now.room, now.relay, now.changed) = (Some(room.clone()), relay, true);
        drop(now);
        (self.told)();
        if stage == TogetherStage::Host {
            let room = room.clone();
            self.in_background(move |all| all.tell(turn, &room));
        }
        self.in_background(move |all| all.listen(turn, &room, stage));
    }

    fn fail(&self, turn: u64, problem: Problem) {
        let mut now = self.now();
        if now.turn != turn {
            return;
        }
        now.turn += 1;
        now.state = TogetherState { problem: Some(problem), news: now.state.news.clone(), ..TogetherState::default() };
        let relay = now.relay.take();
        now.room = None;
        drop(now);
        self.news.notify_all();
        drop(relay);
        (self.told)();
    }

    pub fn leave(self: &Arc<Self>) {
        let mut now = self.now();
        now.turn += 1;
        let (room, relay) = (now.room.take(), now.relay.take());
        now.state = TogetherState { news: now.state.news.clone(), ..TogetherState::default() };
        drop(now);
        self.news.notify_all();
        if let Some(room) = room {
            self.in_background(move |all| {
                // Without it the others notice a little later.
                let _ = all.post(&format!("{}/leave", room.address), &json!({ "token": room.token }));
                drop(relay);
            });
        }
        (self.told)();
    }

    pub fn ask(self: &Arc<Self>, songs: &[SongId]) -> bool {
        let now = self.now();
        let Some(room) = now.room.clone().filter(|_| now.state.stage == TogetherStage::Guest) else { return false };
        let turn = now.turn;
        drop(now);
        let songs = self.names(songs);
        self.in_background(move |all| {
            let count = songs.len();
            let sent = count > 0
                && all.post(&format!("{}/ask", room.address), &json!({ "token": room.token, "songs": songs })).is_ok();
            let text = match (count, sent) {
                (0, _) => "Only songs from YouTube Music can be sent.",
                (_, false) => "The host was not reached.",
                (1, _) => "Sent to the host.",
                _ => "The songs were sent to the host.",
            };
            all.say(turn, text.into());
        });
        true
    }

    fn say(&self, turn: u64, text: String) {
        let mut now = self.now();
        if now.turn == turn {
            now.messages += 1;
            now.state.news = (now.messages, text);
            drop(now);
            (self.told)();
        }
    }

    /// Names that another Melofy understands. A song of this computer has none.
    fn names(&self, songs: &[SongId]) -> Vec<String> {
        songs.iter().filter(|id| id.is_online()).take(AHEAD).filter_map(|id| self.library.lasting_name(*id)).collect()
    }

    fn songs(&self, names: &Value) -> Vec<SongId> {
        let names = names.as_array().into_iter().flatten().take(AHEAD).filter_map(Value::as_str);
        names.filter_map(|name| self.song(name)).collect()
    }

    fn song(&self, name: &str) -> Option<SongId> {
        // A number alone would mean a song of this computer.
        (name.starts_with("song:") && name.contains('\t')).then(|| self.library.song_named(name)).flatten()
    }

    // ---- The host ------------------------------------------------------------------------------

    fn scene(&self) -> (Value, bool) {
        let (player, queue) = (self.player.player(), self.player.queue());
        let playing = matches!(player.state, PlayState::Playing | PlayState::Buffering);
        let Some(song) = &player.song else { return (json!({ "playing": false }), false) };
        let upcoming: Vec<SongId> = queue.upcoming.iter().take(AHEAD).map(|entry| entry.song).collect();
        let scene = json!({
            "song": self.names(&[song.id]).pop(), "title": &*song.title,
            "at": player.position.now().as_millis() as u64, "length": song.length.as_millis() as u64,
            "playing": playing, "runs": player.position.running, "queue": self.names(&upcoming),
        });
        (scene, playing)
    }

    /// Sends what plays, after each change and now and then in between.
    fn tell(&self, turn: u64, room: &Room) {
        let mut last = Instant::now();
        let mut playing = false;
        loop {
            {
                let mut now = self.now();
                while now.turn == turn && !now.changed && !(playing && last.elapsed() >= TICK) {
                    now = self.news.wait_timeout(now, TICK).unwrap_or_else(PoisonError::into_inner).0;
                }
                if now.turn != turn {
                    return;
                }
                now.changed = false;
            }
            // Several changes come together when a song begins.
            thread::sleep(Duration::from_millis(60));
            let scene;
            (scene, playing) = self.scene();
            last = Instant::now();
            // A failure is noticed by the thread that listens; the next tick tries again.
            let _ = self.post(&format!("{}/state", room.address), &json!({ "token": room.token, "state": scene }));
        }
    }

    fn take(&self, turn: u64, asks: &Value) {
        for ask in asks.as_array().into_iter().flatten() {
            let songs = self.songs(&ask["songs"]);
            let who = plain_name(ask["name"].as_str().unwrap_or_default());
            let Some(first) = songs.first().and_then(|id| self.library.song(*id)) else { continue };
            let text = match songs.len() {
                1 => format!("{who} added {}.", first.title),
                count => format!("{who} added {count} songs."),
            };
            self.player.send(Command::QueueSongs { songs: songs.into(), next: false });
            self.say(turn, text);
        }
    }

    // ---- Everybody -----------------------------------------------------------------------------

    fn listen(self: &Arc<Self>, turn: u64, room: &Room, stage: TogetherStage) {
        let (mut seen, mut failed) = (0, 0);
        let mut follower = Follower::default();
        if stage == TogetherStage::Guest {
            self.player.send(Command::SetShuffle(false));
            self.player.send(Command::SetRepeat(Repeat::Off));
        }
        while self.now().turn == turn {
            let answer = self.post(&format!("{}/wait", room.address), &json!({ "token": room.token, "seen": seen }));
            let arrived = Instant::now();
            let answer = match answer {
                Ok(answer) => answer,
                Err(NetError::Status(403 | 404)) => return self.fail(turn, Problem::NotFound),
                Err(_) if failed >= TRIES => return self.fail(turn, Problem::Offline),
                Err(_) => {
                    failed += 1;
                    let now = self.now();
                    if now.turn == turn {
                        drop(self.news.wait_timeout(now, Duration::from_secs(2)));
                    }
                    continue;
                }
            };
            failed = 0;
            let version = answer["version"].as_u64().unwrap_or(0);
            let people = answer["people"].as_array().into_iter().flatten().filter_map(Value::as_str);
            let people: Vec<String> = people.take(crate::relay::MOST_PEOPLE).map(plain_name).collect();
            {
                let mut now = self.now();
                if now.turn != turn {
                    return;
                }
                if now.state.people != people {
                    now.state.people = people;
                    drop(now);
                    (self.told)();
                }
            }
            if stage == TogetherStage::Host {
                self.take(turn, &answer["asks"]);
            } else if version != seen && !answer["state"].is_null() {
                let age = Duration::from_millis(answer["age"].as_u64().unwrap_or(0).min(60_000));
                let scene = self.read(&answer["state"]);
                follower.follow(self, turn, &scene, arrived.checked_sub(age).unwrap_or(arrived));
            }
            seen = version;
        }
    }

    fn read(&self, state: &Value) -> Scene {
        // A day is longer than any song, and a hostile number must not overflow anything.
        let time = |name: &str| Duration::from_millis(state[name].as_u64().unwrap_or(0).min(86_400_000));
        Scene {
            song: state["song"].as_str().and_then(|name| self.song(name)),
            title: plain_name(state["title"].as_str().unwrap_or_default()),
            position: time("at"),
            length: time("length"),
            playing: state["playing"] == true,
            runs: state["runs"] == true,
            queue: self.songs(&state["queue"]),
        }
    }

    fn going(&self, turn: u64) -> bool {
        self.now().turn == turn
    }
}

/// Brings the player of a guest to where the host is.
#[derive(Default)]
struct Follower {
    playing: Option<bool>,
    queue: Vec<SongId>,
    /// A song of the host that nobody else can play, already told.
    foreign: String,
}

impl Follower {
    fn follow(&mut self, all: &Together, turn: u64, scene: &Scene, at: Instant) {
        let Some(song) = scene.song else {
            if scene.length > Duration::ZERO && scene.playing && self.foreign != scene.title {
                self.foreign.clone_from(&scene.title);
                all.say(turn, "The host plays a song from their own computer. Yours goes on with the next one.".into());
                all.player.send(Command::Pause);
                self.playing = Some(false);
            }
            return;
        };
        self.foreign.clear();
        let there = || scene.position + if scene.runs { at.elapsed() } else { Duration::ZERO };
        let mine = all.player.player();
        let playing = matches!(mine.state, PlayState::Playing | PlayState::Buffering);
        let current = mine.song.as_ref().map(|song| song.id);
        if current != Some(song) {
            let ahead = current.is_some() && scene.queue.first().copied() == current;
            if ahead && scene.length.saturating_sub(there()) < END {
                return;
            }
            let mut songs = vec![song];
            songs.extend(&scene.queue);
            all.player.send(Command::PlaySongs(songs.into()));
            if !scene.playing {
                all.player.send(Command::Pause);
            }
            self.queue.clone_from(&scene.queue);
            self.playing = Some(scene.playing);
            // Loading takes its time, and only then is it known how much was missed.
            let begin = Instant::now();
            while begin.elapsed() < Duration::from_secs(8) && all.going(turn) {
                let mine = all.player.player();
                let there_now = mine.song.as_ref().is_some_and(|now| now.id == song);
                if there_now && (mine.position.running || !scene.playing && mine.state == PlayState::Paused) {
                    break;
                }
                thread::sleep(Duration::from_millis(30));
            }
            if all.going(turn) {
                self.move_to(all, there());
            }
            return;
        }
        if self.queue != scene.queue {
            all.player.send(Command::ClearUpcoming);
            all.player.send(Command::QueueSongs { songs: scene.queue.as_slice().into(), next: false });
            self.queue.clone_from(&scene.queue);
        }
        // A guest who has paused for themselves stays so until the host begins again.
        if self.playing.replace(scene.playing) != Some(scene.playing) && playing != scene.playing {
            all.player.send(if scene.playing { Command::Play } else { Command::Pause });
        }
        if mine.position.running && scene.runs || !scene.playing {
            self.move_to(all, there());
        }
    }

    fn move_to(&self, all: &Together, there: Duration) {
        if all.player.player().position.now().abs_diff(there) > CLOSE {
            all.player.send(Command::SeekTo(there));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_invitation_is_an_address_with_a_code() {
        let good = "http://192.168.1.5:47600/ABC234";
        for text in [good, "  http://192.168.1.5:47600/ABC234/ ", "Come in: http://192.168.1.5:47600/ABC234 now"] {
            assert_eq!(invitation(text).as_deref(), Some(good), "{text}");
        }
        assert!(invitation("https://music.example/melofy/XYZ789").is_some());
        for text in ["", "ABC234", "https://example.com", "https://example.com/watch?v=ABC234", "ftp://a/ABC234"] {
            assert_eq!(invitation(text), None, "{text}");
        }
    }
}
