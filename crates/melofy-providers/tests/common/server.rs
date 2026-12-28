//! A small OpenSubsonic server on 127.0.0.1 that can misbehave on request.
//!
//! `/rest/...` speaks the protocol; `/plain/song` hands out the song if `ticket` is valid.

use std::collections::{HashSet, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use md5::{Digest, Md5};

pub const KEY: &str = "key-4711-secret";
pub const USER: &str = "tester";
pub const PASSWORD: &str = "pass-0815-secret";

#[derive(Clone, Debug)]
pub struct Request {
    pub at: Instant,
    pub path: String,
    pub query: Vec<(String, String)>,
    pub headers: Vec<(String, String)>,
}

impl Request {
    pub fn parameter(&self, name: &str) -> Option<&str> {
        self.query.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
    /// The first byte of the requested range.
    pub fn range_start(&self) -> Option<u64> {
        self.header("range")?.strip_prefix("bytes=")?.split('-').next()?.parse().ok()
    }
}

/// How the server behaves. The default is: well.
#[derive(Default)]
pub struct Behaviour {
    pub song: Arc<Vec<u8>>,
    pub cover: Vec<u8>,
    /// Before each answer.
    pub delay: Duration,
    /// For the next answers with sound: close after so many bytes. `None` is a normal answer.
    pub drops: VecDeque<Option<usize>>,
    /// Stop sending after so many bytes of sound, but keep the connection.
    pub stall_after: Option<usize>,
    /// Answer 503 so many times, with this Retry-After.
    pub busy: u32,
    pub retry_after: Option<String>,
    /// Added to the length that is declared for the song.
    pub wrong_length: i64,
    pub ignore_ranges: bool,
    /// Send no length at all; the end of the connection is the end of the song.
    pub no_length: bool,
    /// Tickets and salts that are refused from now on, with this status.
    pub expired: HashSet<String>,
    pub refusal: Option<u16>,
    /// Replaces the answer to every `/rest/` method except `stream`.
    pub json: Option<Vec<u8>>,
    pub json_without_length: bool,
    pub no_lyrics: bool,
    pub redirect: Option<String>,
}

struct State {
    behaviour: Mutex<Behaviour>,
    requests: Mutex<Vec<Request>>,
    connections: AtomicUsize,
    stop: AtomicBool,
}

pub struct FakeServer {
    pub port: u16,
    state: Arc<State>,
}

impl FakeServer {
    pub fn new(song: Vec<u8>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let behaviour =
            Behaviour { song: Arc::new(song), cover: super::png(300), ..Behaviour::default() };
        let state = Arc::new(State {
            behaviour: Mutex::new(behaviour),
            requests: Mutex::default(),
            connections: AtomicUsize::new(0),
            stop: AtomicBool::new(false),
        });
        let shared = state.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                if shared.stop.load(Ordering::Relaxed) {
                    return;
                }
                shared.connections.fetch_add(1, Ordering::Relaxed);
                let state = shared.clone();
                thread::spawn(move || while serve(&stream, &state).is_some() {});
            }
        });
        Self { port, state }
    }

    pub fn base(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
    pub fn plain(&self, ticket: &str) -> String {
        format!("{}/plain/song?ticket={ticket}", self.base())
    }
    pub fn set(&self, change: impl FnOnce(&mut Behaviour)) {
        change(&mut self.state.behaviour.lock().unwrap());
    }
    pub fn requests(&self) -> Vec<Request> {
        self.state.requests.lock().unwrap().clone()
    }
    pub fn connections(&self) -> usize {
        self.state.connections.load(Ordering::Relaxed)
    }
    /// Refuses all addresses for the song that were used so far.
    pub fn expire_addresses(&self) {
        let used: Vec<String> = self.requests().iter().filter_map(ticket).collect();
        self.set(|b| b.expired.extend(used));
    }
}

impl Drop for FakeServer {
    fn drop(&mut self) {
        self.state.stop.store(true, Ordering::Relaxed);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
    }
}

/// What makes one address for the song different from the next.
fn ticket(request: &Request) -> Option<String> {
    let song = request.path == "/plain/song" || request.path == "/rest/stream";
    let ticket = request.parameter("ticket").or_else(|| request.parameter("s"));
    ticket.filter(|_| song).map(str::to_owned)
}

/// Answers one request. `None` ends the connection.
fn serve(stream: &TcpStream, state: &State) -> Option<()> {
    stream.set_nodelay(true).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(30))).ok()?;
    let request = read_request(stream)?;
    state.requests.lock().unwrap().push(request.clone());
    let delay = state.behaviour.lock().unwrap().delay;
    thread::sleep(delay);

    let mut behaviour = state.behaviour.lock().unwrap();
    if let Some(target) = &behaviour.redirect {
        return answer(stream, 302, &format!("Location: {target}\r\n"), b"");
    }
    if behaviour.busy > 0 {
        behaviour.busy -= 1;
        let header = behaviour.retry_after.as_ref().map(|v| format!("Retry-After: {v}\r\n"));
        return answer(stream, 503, &header.unwrap_or_default(), b"");
    }
    if ticket(&request).is_some_and(|ticket| behaviour.expired.contains(&ticket)) {
        return answer(stream, behaviour.refusal.unwrap_or(401), "", b"");
    }
    if request.path == "/plain/song" {
        return sound(stream, &request, behaviour);
    }
    let Some(method) = request.path.strip_prefix("/rest/") else {
        return answer(stream, 404, "", b"");
    };
    if method == "stream" && signed_in(&request) {
        return sound(stream, &request, behaviour);
    }
    if method == "getCoverArt" && signed_in(&request) && request.parameter("id") == Some("cov-1") {
        return answer(stream, 200, "Content-Type: image/png\r\n", &behaviour.cover);
    }
    let json = match &behaviour.json {
        Some(json) => json.clone(),
        None => method_answer(method, &request, &behaviour).into_bytes(),
    };
    if behaviour.json_without_length {
        drop(behaviour);
        let mut stream = stream;
        stream.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n").ok()?;
        stream.write_all(&json).ok()?;
        return None;
    }
    drop(behaviour);
    answer(stream, 200, "Content-Type: application/json\r\n", &json)
}

fn read_request(stream: &TcpStream) -> Option<Request> {
    // The client never sends the next request before it has the answer, so nothing is lost here.
    let mut lines = BufReader::new(stream).lines();
    let first = lines.next()?.ok()?;
    let target = first.split(' ').nth(1)?.to_owned();
    let mut headers = Vec::new();
    for line in lines {
        let line = line.ok()?;
        if line.is_empty() {
            break;
        }
        let (name, value) = line.split_once(':')?;
        headers.push((name.to_owned(), value.trim().to_owned()));
    }
    let url = url::Url::parse(&format!("http://fake{target}")).ok()?;
    let query = url.query_pairs().into_owned().collect();
    Some(Request { at: Instant::now(), path: url.path().into(), query, headers })
}

fn answer(mut stream: &TcpStream, status: u16, headers: &str, body: &[u8]) -> Option<()> {
    let head =
        format!("HTTP/1.1 {status} Fake\r\n{headers}Content-Length: {}\r\n\r\n", body.len());
    stream.write_all(head.as_bytes()).ok()?;
    stream.write_all(body).ok()
}

fn sound(
    mut stream: &TcpStream,
    request: &Request,
    mut behaviour: std::sync::MutexGuard<'_, Behaviour>,
) -> Option<()> {
    let song = behaviour.song.clone();
    let declared = (song.len() as i64 + behaviour.wrong_length) as usize;
    let drop_after = behaviour.drops.pop_front().flatten();
    let stall_after = behaviour.stall_after;
    let no_length = behaviour.no_length;
    let range = request.header("range").and_then(|r| r.strip_prefix("bytes=")?.split_once('-'));
    let range = range.filter(|_| !behaviour.ignore_ranges);
    drop(behaviour);

    let (head, body) = match range {
        Some((first, last)) => {
            let first: usize = first.parse().ok()?;
            let last = last.parse::<u64>().map_or(usize::MAX, |n| n as usize).min(declared.max(1) - 1);
            if first >= song.len() {
                let range = format!("Content-Range: bytes */{}\r\n", song.len());
                return answer(stream, 416, &range, b"");
            }
            let length = last + 1 - first;
            let head = format!(
                "HTTP/1.1 206 Partial\r\nContent-Range: bytes {first}-{last}/{declared}\r\n\
                 Content-Length: {length}\r\n"
            );
            (head, &song[first..(last + 1).min(song.len())])
        }
        None if no_length => ("HTTP/1.1 200 OK\r\nConnection: close\r\n".into(), &song[..]),
        None => (format!("HTTP/1.1 200 OK\r\nContent-Length: {declared}\r\n"), &song[..]),
    };
    stream.write_all(format!("{head}Content-Type: audio/wav\r\n\r\n").as_bytes()).ok()?;
    if let Some(count) = stall_after.filter(|count| *count < body.len()) {
        stream.write_all(&body[..count]).ok()?;
        thread::sleep(Duration::from_secs(3));
        return None;
    }
    let sent = &body[..drop_after.unwrap_or(usize::MAX).min(body.len())];
    stream.write_all(sent).ok()?;
    // Fewer bytes than declared: only closing the connection tells the client.
    let complete = drop_after.is_none() && declared <= song.len() && !no_length;
    complete.then_some(())
}

fn signed_in(request: &Request) -> bool {
    if let Some(key) = request.parameter("apiKey") {
        return key == KEY && request.parameter("u").is_none();
    }
    let (Some(token), Some(salt)) = (request.parameter("t"), request.parameter("s")) else {
        return false;
    };
    let expected: String =
        Md5::digest(format!("{PASSWORD}{salt}")).iter().map(|b| format!("{b:02x}")).collect();
    request.parameter("u") == Some(USER) && token == expected
}

pub fn ok(payload: &str) -> String {
    let comma = if payload.is_empty() { "" } else { "," };
    format!(
        r#"{{"subsonic-response":{{"status":"ok","version":"1.16.1","type":"fake","serverVersion":"1","openSubsonic":true{comma}{payload}}}}}"#
    )
}

pub fn failed(code: i32) -> String {
    format!(
        r#"{{"subsonic-response":{{"status":"failed","version":"1.16.1","error":{{"code":{code},"message":"text with {KEY}"}}}}}}"#
    )
}

fn method_answer(method: &str, request: &Request, behaviour: &Behaviour) -> String {
    if method == "getOpenSubsonicExtensions" {
        let lyrics = if behaviour.no_lyrics { "" } else { r#",{"name":"songLyrics","versions":[1]}"# };
        return ok(&format!(
            r#""openSubsonicExtensions":[{{"name":"apiKeyAuthentication","versions":[1]}}{lyrics}]"#
        ));
    }
    if !signed_in(request) {
        return failed(if request.parameter("apiKey").is_some() { 44 } else { 40 });
    }
    let size = behaviour.song.len();
    let song = |n: u32| {
        format!(
            r#"{{"id":"so-{n}","parent":"al-1","isDir":false,"title":"Paper Boat {n}","album":"Invented Album","artist":"Nobody Real","track":{n},"coverArt":"cov-1","size":{size},"contentType":"audio/wav","suffix":"wav","duration":61}}"#
        )
    };
    let album = |n: u32| {
        format!(
            r#""id":"al-{n}","name":"Invented Album {n}","artist":"Nobody Real","coverArt":"cov-1","songCount":3,"duration":183,"created":"2026-01-01T00:00:00Z""#
        )
    };
    let number = |name: &str| request.parameter(name).and_then(|v| v.parse::<u32>().ok());
    match (method, request.parameter("id")) {
        ("ping", _) => ok(""),
        ("getSong", Some("so-1")) => ok(&format!(r#""song":{}"#, song(1))),
        ("getSong", Some("so-2")) => ok(&format!(r#""song":{}"#, song(2))),
        ("getAlbum", Some("al-1")) => {
            let songs = [song(1), song(2), song(3)].join(",");
            ok(&format!(r#""album":{{{},"song":[{songs}]}}"#, album(1)))
        }
        ("getAlbumList2", _) => {
            let (size, offset) = (number("size").unwrap_or(10), number("offset").unwrap_or(0));
            let albums: Vec<String> =
                (1..=5).skip(offset as usize).take(size as usize).map(|n| format!("{{{}}}", album(n))).collect();
            ok(&format!(r#""albumList2":{{"album":[{}]}}"#, albums.join(",")))
        }
        ("search3", _) if request.parameter("query").is_some_and(|q| q.contains("Paper")) => {
            let songs: Vec<String> =
                (1..=3).take(number("songCount").unwrap_or(20) as usize).map(song).collect();
            ok(&format!(r#""searchResult3":{{"song":[{}]}}"#, songs.join(",")))
        }
        ("search3", _) => ok(r#""searchResult3":{}"#),
        ("getLyricsBySongId", Some("so-1")) => ok(
            r#""lyricsList":{"structuredLyrics":[{"lang":"xxx","synced":false,"line":[{"value":"plain"}]},{"lang":"eng","synced":true,"offset":100,"line":[{"start":50,"value":"a boat of paper"},{"start":1600,"value":""},{"start":2600,"value":"sails away"}]}]}"#,
        ),
        ("getLyricsBySongId", _) => ok(r#""lyricsList":{}"#),
        _ => failed(70),
    }
}
