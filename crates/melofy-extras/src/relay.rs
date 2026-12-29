//! The meeting place: rooms in memory, over plain HTTP with small JSON documents. It keeps no
//! files and writes nothing down. The same code runs inside Melofy for the home network, and as
//! the program `melofy-relay` for the internet.
//!
//! `POST /new` opens a room; `POST /CODE/join|state|wait|ask|leave` do the rest. `wait` answers
//! when something is new, or after some seconds.

use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// Without signs that look alike.
const SIGNS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
const CODE: usize = 6;
const MOST_ROOMS: usize = 500;
pub const MOST_PEOPLE: usize = 16;
const MOST_ASKS: usize = 50;
/// A state with twenty songs has about 8 KB.
const MOST_BYTES: usize = 64 * 1024;
const MOST_CONNECTIONS: usize = 1_000;
/// Shorter than the patience of the clients and of web servers in between.
const WAIT: Duration = Duration::from_secs(12);
/// Somebody who has not asked for so long is gone.
const GONE: Duration = Duration::from_secs(40);
const IDLE: Duration = Duration::from_secs(60);

pub struct Relay {
    address: SocketAddr,
    shared: Arc<Shared>,
}

#[derive(Default)]
struct Shared {
    rooms: Mutex<HashMap<String, Room>>,
    news: Condvar,
    ended: AtomicBool,
    connections: AtomicUsize,
}

struct Room {
    /// The first is the host.
    people: Vec<Person>,
    state: Value,
    /// When the state arrived, so that nobody's clock has to be right.
    since: Instant,
    version: u64,
    asks: Vec<Value>,
}

struct Person {
    token: String,
    name: String,
    seen: Instant,
}

type Reply = Result<Value, u16>;

impl Relay {
    /// Serves until it is dropped.
    pub fn start(address: &str) -> io::Result<Self> {
        let listener = TcpListener::bind(address)?;
        let relay = Self { address: listener.local_addr()?, shared: Arc::default() };
        let shared = relay.shared.clone();
        thread::Builder::new().name("melofy-relay".into()).stack_size(128 * 1024).spawn(move || {
            for stream in listener.incoming() {
                if shared.ended.load(Ordering::Acquire) {
                    return;
                }
                let Ok(stream) = stream else {
                    // Out of handles, for example. A short rest instead of a busy circle.
                    thread::sleep(Duration::from_millis(50));
                    continue;
                };
                let shared = shared.clone();
                if shared.connections.fetch_add(1, Ordering::AcqRel) >= MOST_CONNECTIONS {
                    shared.connections.fetch_sub(1, Ordering::AcqRel);
                    continue;
                }
                let served = shared.clone();
                let started = thread::Builder::new().stack_size(128 * 1024).spawn(move || {
                    // A broken connection concerns only the one who had it.
                    let _ = serve(stream, &served);
                    served.connections.fetch_sub(1, Ordering::AcqRel);
                });
                if started.is_err() {
                    shared.connections.fetch_sub(1, Ordering::AcqRel);
                }
            }
        })?;
        Ok(relay)
    }

    pub fn address(&self) -> SocketAddr {
        self.address
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.shared.ended.store(true, Ordering::Release);
        self.shared.rooms().clear();
        self.shared.news.notify_all();
        // Wakes up the thread that waits for visitors, so that the port is free again.
        let mut own = self.address;
        if own.ip().is_unspecified() {
            own.set_ip(std::net::Ipv4Addr::LOCALHOST.into());
        }
        let _ = TcpStream::connect_timeout(&own, Duration::from_millis(500));
    }
}

fn serve(mut stream: TcpStream, shared: &Shared) -> io::Result<()> {
    stream.set_read_timeout(Some(IDLE))?;
    stream.set_write_timeout(Some(IDLE))?;
    stream.set_nodelay(true)?;
    let mut reader = BufReader::with_capacity(2048, stream.try_clone()?);
    while !shared.ended.load(Ordering::Acquire) {
        let Some((path, body)) = request(&mut reader)? else { return Ok(()) };
        let reply = match body {
            Ok(body) => shared.answer(&path, &body),
            Err(status) => Err(status),
        };
        let (status, text) = match reply {
            Ok(value) => (200, value.to_string()),
            Err(status) => (status, "{}".into()),
        };
        write!(
            stream,
            "HTTP/1.1 {status} -\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{text}",
            text.len()
        )?;
        if status == 413 {
            break;
        }
    }
    Ok(())
}

/// Path and document of one request; `None` when the other side has gone.
fn request(reader: &mut impl BufRead) -> io::Result<Option<(String, Result<Value, u16>)>> {
    let mut head = Vec::new();
    // First line and headers together, never more than this.
    let mut limited = reader.by_ref().take(8 * 1024);
    loop {
        let begin = head.len();
        if limited.read_until(b'\n', &mut head)? == 0 {
            return Ok(None);
        }
        if head[begin..].trim_ascii().is_empty() {
            break;
        }
    }
    let head = String::from_utf8_lossy(&head);
    let mut lines = head.lines();
    let mut first = lines.next().unwrap_or_default().split(' ');
    let (method, path) = (first.next().unwrap_or_default(), first.next().unwrap_or_default().to_owned());
    let length = lines
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .map_or(Some(0), |(_, value)| value.trim().parse::<usize>().ok());
    if method != "POST" {
        return Ok(Some((path, Err(405))));
    }
    let Some(length) = length.filter(|length| *length <= MOST_BYTES) else { return Ok(Some((path, Err(413)))) };
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    Ok(Some((path, serde_json::from_slice(&body).map_err(|_| 400))))
}

pub(crate) fn random(signs: usize) -> io::Result<String> {
    let mut bytes = vec![0; signs];
    getrandom::fill(&mut bytes).map_err(|error| io::Error::other(error.to_string()))?;
    Ok(bytes.iter().map(|byte| char::from(SIGNS[usize::from(*byte) % SIGNS.len()])).collect())
}

/// What somebody calls themselves, short and in one line.
pub(crate) fn plain_name(name: &str) -> String {
    let hidden = |c: char| {
        c.is_control() || matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
    };
    let name: String = name.trim().chars().filter(|c| !hidden(*c)).take(30).collect();
    if name.trim().is_empty() { "Somebody".into() } else { name.trim().to_owned() }
}

impl Shared {
    fn rooms(&self) -> MutexGuard<'_, HashMap<String, Room>> {
        self.rooms.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn answer(&self, path: &str, body: &Value) -> Reply {
        // Behind a web server the path can begin with something of its own.
        let mut parts = path.trim_matches('/').rsplit('/');
        let what = parts.next().unwrap_or_default();
        let name = || plain_name(body["name"].as_str().unwrap_or_default());
        let mut rooms = self.rooms();
        self.sweep(&mut rooms);
        if what == "new" {
            if rooms.len() >= MOST_ROOMS {
                return Err(503);
            }
            let (code, token) = (random(CODE).map_err(|_| 500_u16)?, random(32).map_err(|_| 500_u16)?);
            let host = Person { token: token.clone(), name: name(), seen: Instant::now() };
            let room = Room { people: vec![host], state: Value::Null, since: Instant::now(), version: 1, asks: vec![] };
            if rooms.contains_key(&code) {
                return Err(503);
            }
            rooms.insert(code.clone(), room);
            return Ok(json!({ "code": code, "token": token }));
        }
        let code = parts.next().unwrap_or_default().to_ascii_uppercase();
        let room = rooms.get_mut(&code).ok_or(404_u16)?;
        if what == "join" {
            if room.people.len() >= MOST_PEOPLE {
                return Err(409);
            }
            let token = random(32).map_err(|_| 500_u16)?;
            room.people.push(Person { token: token.clone(), name: name(), seen: Instant::now() });
            room.version += 1;
            self.news.notify_all();
            return Ok(json!({ "token": token }));
        }
        let token = body["token"].as_str().unwrap_or_default();
        let at = room.people.iter().position(|person| person.token == token).ok_or(403_u16)?;
        room.people[at].seen = Instant::now();
        match what {
            "state" if at == 0 => {
                (room.state, room.since) = (body["state"].clone(), Instant::now());
                room.version += 1;
            }
            "ask" if at > 0 => {
                if room.asks.len() >= MOST_ASKS {
                    return Err(429);
                }
                room.asks.push(json!({ "name": room.people[at].name, "songs": body["songs"] }));
                room.version += 1;
            }
            "leave" if at == 0 => {
                rooms.remove(&code);
            }
            "leave" => {
                room.people.remove(at);
                room.version += 1;
            }
            "wait" => {
                let seen = body["seen"].as_u64().unwrap_or(0);
                let token = token.to_owned();
                drop(rooms);
                return self.wait(&code, &token, seen);
            }
            _ => return Err(403),
        }
        self.news.notify_all();
        Ok(json!({}))
    }

    fn wait(&self, code: &str, token: &str, seen: u64) -> Reply {
        let end = Instant::now() + WAIT;
        let mut rooms = self.rooms();
        loop {
            let room = rooms.get_mut(code).ok_or(404_u16)?;
            let at = room.people.iter().position(|person| person.token == token).ok_or(404_u16)?;
            let now = Instant::now();
            if room.version != seen || now >= end {
                room.people[at].seen = now;
                let people: Vec<&str> = room.people.iter().map(|person| person.name.as_str()).collect();
                let asks = if at == 0 { std::mem::take(&mut room.asks) } else { Vec::new() };
                return Ok(json!({
                    "version": room.version, "people": people, "asks": asks,
                    "state": room.state, "age": room.since.elapsed().as_millis() as u64,
                }));
            }
            rooms = self.news.wait_timeout(rooms, end - now).unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    /// Guests who are gone, and rooms without their host.
    fn sweep(&self, rooms: &mut HashMap<String, Room>) {
        let gone = |person: &Person| person.seen.elapsed() > GONE;
        let before = rooms.len();
        rooms.retain(|_, room| !room.people.first().is_none_or(gone));
        let mut changed = rooms.len() != before;
        for room in rooms.values_mut() {
            let people = room.people.len();
            room.people.retain(|person| !gone(person));
            if room.people.len() != people {
                room.version += 1;
                changed = true;
            }
        }
        if changed {
            self.news.notify_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strange_requests_are_refused() {
        let relay = Relay::start("127.0.0.1:0").unwrap();
        let ask = |text: &str| {
            let mut stream = TcpStream::connect(relay.address()).unwrap();
            stream.write_all(text.as_bytes()).unwrap();
            let mut line = String::new();
            BufReader::new(stream).read_line(&mut line).unwrap();
            line.split(' ').nth(1).unwrap().to_owned()
        };
        assert_eq!(ask("GET / HTTP/1.1\r\n\r\n"), "405");
        assert_eq!(ask("POST /new HTTP/1.1\r\nContent-Length: 99999999999\r\n\r\n"), "413");
        assert_eq!(ask("POST /new HTTP/1.1\r\nContent-Length: 3\r\n\r\nabc"), "400");
        assert_eq!(ask("POST /AAAAAA/join HTTP/1.1\r\nContent-Length: 2\r\n\r\n{}"), "404");
        assert_eq!(ask("POST /new HTTP/1.1\r\nContent-Length: 2\r\n\r\n{}"), "200");
        assert_eq!(plain_name(" \u{202E}\n "), "Somebody");
        assert_eq!(plain_name(&"é".repeat(99)).chars().count(), 30);
    }
}
