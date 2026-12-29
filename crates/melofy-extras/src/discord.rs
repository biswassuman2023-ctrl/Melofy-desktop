//! "Listening to …" in Discord, over the pipe that Discord opens for programs of the same user.
//! Documentation: <https://discord.com/developers/docs/topics/rpc>.

use std::io::{self, Read, Write};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

pub trait Pipe: Read + Write + Send {}
impl<T: Read + Write + Send> Pipe for T {}
/// Finds Discord, or nothing while it does not run.
pub type Open = Box<dyn Fn() -> Option<Box<dyn Pipe>> + Send>;

/// Discord takes five changes in twenty seconds.
const GAP: Duration = Duration::from_secs(4);
const AGAIN: Duration = Duration::from_secs(20);
/// Listening, not playing a game.
const LISTENING: u8 = 2;
const MOST_BYTES: u32 = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// An address on the internet, or empty.
    pub picture: String,
    /// Milliseconds since 1970.
    pub start: u64,
    pub end: Option<u64>,
}

impl Shown {
    /// The same for whoever looks at it: small differences come from measuring the time.
    fn same(&self, other: &Self) -> bool {
        let near = |a: u64, b: u64| a.abs_diff(b) < 1_500;
        near(self.start, other.start)
            && self.end.zip(other.end).is_none_or(|(a, b)| near(a, b))
            && Self { start: 0, end: None, ..self.clone() } == Self { start: 0, end: None, ..other.clone() }
    }
}

pub struct Discord {
    application: String,
    open: Open,
    pipe: Option<Box<dyn Pipe>>,
    /// What Discord shows. The outer `None` means that it is not known.
    told: Option<Option<Shown>>,
    last: Option<Instant>,
    looked: Option<Instant>,
    pub wrong: bool,
    count: u64,
}

#[cfg(windows)]
pub fn open_pipe() -> Option<Box<dyn Pipe>> {
    (0..10).find_map(|number| {
        let path = format!(r"\\.\pipe\discord-ipc-{number}");
        let file = std::fs::OpenOptions::new().read(true).write(true).open(path).ok()?;
        Some(Box::new(file) as Box<dyn Pipe>)
    })
}

#[cfg(not(windows))]
pub fn open_pipe() -> Option<Box<dyn Pipe>> {
    None
}

fn send(pipe: &mut dyn Pipe, kind: u32, value: &Value) -> io::Result<()> {
    let text = value.to_string();
    // In one step: Discord reads a message at a time.
    let mut all = Vec::with_capacity(text.len() + 8);
    all.extend(kind.to_le_bytes());
    all.extend((text.len() as u32).to_le_bytes());
    all.extend(text.as_bytes());
    pipe.write_all(&all)
}

fn receive(pipe: &mut dyn Pipe) -> io::Result<(u32, Value)> {
    let mut head = [0; 8];
    pipe.read_exact(&mut head)?;
    let number = |at: usize| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
    if number(4) > MOST_BYTES {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut text = vec![0; number(4) as usize];
    pipe.read_exact(&mut text)?;
    Ok((number(0), serde_json::from_slice(&text)?))
}

/// The answer to what was sent before. Discord asks now and then whether somebody is still there.
fn answer(pipe: &mut dyn Pipe) -> io::Result<Value> {
    loop {
        match receive(pipe)? {
            (1, value) => return Ok(value),
            (3, value) => send(pipe, 4, &value)?,
            (2, value) if value["code"] == 4000 => return Err(io::ErrorKind::PermissionDenied.into()),
            (2, _) => return Err(io::ErrorKind::ConnectionReset.into()),
            _ => {}
        }
    }
}

/// Discord takes texts of 2 to 128 signs.
fn fitting(text: &str) -> String {
    let text: String = text.chars().take(128).collect();
    if text.chars().count() < 2 { format!("{text}\u{2800}\u{2800}") } else { text }
}

impl Discord {
    pub fn new(application: &str, open: Open) -> Self {
        Self {
            application: application.into(),
            open,
            pipe: None,
            told: None,
            last: None,
            looked: None,
            wrong: false,
            count: 0,
        }
    }

    pub fn connected(&self) -> bool {
        self.pipe.is_some()
    }

    /// Brings Discord to this state, and says after which time it wants to be called again.
    pub fn show(&mut self, wish: Option<&Shown>) -> Option<Duration> {
        let known = match (&self.told, wish) {
            (Some(Some(told)), Some(wish)) => told.same(wish),
            (Some(None) | None, None) => true,
            _ => false,
        };
        if self.wrong || known && (self.pipe.is_some() || wish.is_none()) {
            return None;
        }
        let rest = |since: Option<Instant>, time: Duration| since.and_then(|at| time.checked_sub(at.elapsed()));
        if self.pipe.is_none() {
            if let Some(rest) = rest(self.looked, AGAIN) {
                return Some(rest);
            }
            self.looked = Some(Instant::now());
        } else if let Some(rest) = rest(self.last, GAP) {
            return Some(rest);
        }
        match self.tell(wish) {
            Ok(()) => {
                self.told = Some(wish.cloned());
                self.last = Some(Instant::now());
                None
            }
            Err(error) => {
                (self.pipe, self.told) = (None, None);
                self.wrong = error.kind() == io::ErrorKind::PermissionDenied;
                (!self.wrong).then_some(AGAIN)
            }
        }
    }

    fn tell(&mut self, wish: Option<&Shown>) -> io::Result<()> {
        if self.pipe.is_none() {
            let mut pipe = (self.open)().ok_or(io::ErrorKind::NotFound)?;
            send(&mut *pipe, 0, &json!({ "v": 1, "client_id": self.application }))?;
            answer(&mut *pipe)?;
            self.pipe = Some(pipe);
        }
        let Some(pipe) = &mut self.pipe else { return Err(io::ErrorKind::NotConnected.into()) };
        let activity = wish.map(|song| {
            let mut activity = json!({
                "type": LISTENING, "details": fitting(&song.title), "timestamps": { "start": song.start },
            });
            if !song.artist.is_empty() {
                activity["state"] = fitting(&song.artist).into();
            }
            if let Some(end) = song.end {
                activity["timestamps"]["end"] = end.into();
            }
            if !song.picture.is_empty() && song.picture.len() <= 256 {
                activity["assets"] = json!({ "large_image": song.picture });
                if !song.album.is_empty() {
                    activity["assets"]["large_text"] = fitting(&song.album).into();
                }
            }
            activity
        });
        self.count += 1;
        let arguments = json!({ "pid": std::process::id(), "activity": activity });
        send(&mut **pipe, 1, &json!({ "cmd": "SET_ACTIVITY", "args": arguments, "nonce": self.count.to_string() }))?;
        answer(&mut **pipe).map(|_| ())
    }
}
