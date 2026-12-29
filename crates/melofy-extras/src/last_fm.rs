//! Tells Last.fm what was heard, over its official interface: <https://www.last.fm/api>. The user
//! allows it on the page of Last.fm; Melofy never sees the password.

use std::collections::VecDeque;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use md5::{Digest, Md5};
use melofy_api::{Problem, Vault};
use melofy_net::{Address, HttpClient, NetError};
use serde_json::{Value, json};

const SERVICE: &str = "https://ws.audioscrobbler.com/2.0/";
const ALLOW: &str = "https://www.last.fm/api/auth/";
const KEY: &str = "last.fm key";
const SESSION: &str = "last.fm session";
const NAME: &str = "last.fm name";
const MAX_ANSWER: usize = 512 * 1024;
/// As many as Last.fm takes at once.
const BATCH: usize = 50;
/// Songs that wait for a connection.
const MOST_WAITING: usize = 1_000;
/// Last.fm does not take older ones.
const OLDEST: u64 = 13 * 24 * 60 * 60;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heard {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Zero if unknown.
    pub seconds: u64,
    /// Seconds since 1970.
    pub began: u64,
}

#[derive(Clone)]
pub struct Places {
    pub service: String,
    pub allow: String,
    /// Between two questions whether the user has decided.
    pub pace: Duration,
}

impl Default for Places {
    fn default() -> Self {
        Self { service: SERVICE.into(), allow: ALLOW.into(), pace: Duration::from_secs(3) }
    }
}

pub struct LastFm {
    client: HttpClient,
    vault: Arc<dyn Vault>,
    places: Places,
    turn: AtomicU64,
    /// Songs that could not be told yet, also in a file.
    waiting: Mutex<VecDeque<Heard>>,
    file: Option<PathBuf>,
}

fn reason(error: NetError) -> Problem {
    match error {
        NetError::Offline | NetError::TimedOut | NetError::Tls | NetError::Status(500..=599) => Problem::Offline,
        NetError::Busy { .. } => Problem::Busy,
        NetError::Status(401 | 403) => Problem::NeedsSignIn,
        _ => Problem::Unsupported,
    }
}

fn is_key(text: &str) -> bool {
    text.len() == 32 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The sum of all names and values in the order of the names, with the secret behind them.
fn signature(fields: &[(String, String)], secret: &str) -> String {
    let mut sorted: Vec<_> = fields.iter().collect();
    sorted.sort();
    let mut sum = Md5::new();
    for (name, value) in sorted {
        sum.update(name.as_bytes());
        sum.update(value.as_bytes());
    }
    sum.update(secret.as_bytes());
    sum.finalize().iter().map(|byte| format!("{byte:02x}")).collect()
}

fn read(value: &Value) -> Option<Heard> {
    let text = |name: &str| value[name].as_str().unwrap_or_default().to_owned();
    let heard = Heard {
        title: text("title"),
        artist: text("artist"),
        album: text("album"),
        seconds: value["seconds"].as_u64().unwrap_or(0),
        began: value["began"].as_u64()?,
    };
    (!heard.title.is_empty()).then_some(heard)
}

impl LastFm {
    pub fn new(client: HttpClient, vault: Arc<dyn Vault>, places: Places, file: Option<PathBuf>) -> Self {
        let text = file.as_ref().and_then(|path| fs::read(path).ok());
        let waiting = text.and_then(|text| serde_json::from_slice::<Vec<Value>>(&text).ok()).unwrap_or_default();
        let waiting = waiting.iter().filter_map(read).take(MOST_WAITING).collect();
        Self { client, vault, places, turn: AtomicU64::new(0), waiting: Mutex::new(waiting), file }
    }

    fn key(&self) -> Option<(String, String)> {
        let key = self.vault.read(KEY)?;
        key.split_once('\n').map(|(key, secret)| (key.into(), secret.into()))
    }

    pub fn has_key(&self) -> bool {
        self.key().is_some()
    }

    /// False if the texts cannot be a key.
    pub fn set_key(&self, key: &str, secret: &str) -> bool {
        let (key, secret) = (key.trim(), secret.trim());
        is_key(key) && is_key(secret) && self.vault.write(KEY, &format!("{key}\n{secret}"))
    }

    pub fn forget_key(&self) {
        self.sign_out();
        self.vault.forget(KEY);
    }

    pub fn is_signed_in(&self) -> bool {
        self.vault.read(SESSION).is_some()
    }

    pub fn name(&self) -> String {
        self.vault.read(NAME).unwrap_or_default()
    }

    pub fn sign_out(&self) {
        self.cancel();
        self.vault.forget(SESSION);
        self.vault.forget(NAME);
    }

    pub fn cancel(&self) {
        self.turn.fetch_add(1, Ordering::AcqRel);
    }

    fn call(&self, method: &str, fields: Vec<(String, String)>, session: bool) -> Result<Value, Problem> {
        let (key, secret) = self.key().ok_or(Problem::NeedsSignIn)?;
        let mut fields = fields;
        fields.extend([("method".into(), method.into()), ("api_key".into(), key)]);
        if session {
            fields.push(("sk".into(), self.vault.read(SESSION).ok_or(Problem::NeedsSignIn)?));
        }
        fields.push(("api_sig".into(), signature(&fields, &secret)));
        fields.push(("format".into(), "json".into()));
        let fields: Vec<(&str, &str)> = fields.iter().map(|(name, value)| (&**name, &**value)).collect();
        let answer = self.client.post_form(&Address::new(self.places.service.clone()), &fields, MAX_ANSWER);
        let answer: Value = serde_json::from_slice(&answer.map_err(reason)?.bytes).map_err(|_| Problem::Unsupported)?;
        // Some mistakes come with the status of a success.
        match answer["error"].as_u64() {
            None => Ok(answer),
            Some(11 | 16) => Err(Problem::Offline),
            Some(29) => Err(Problem::Busy),
            Some(4 | 9 | 10 | 13 | 14 | 26) => Err(Problem::NeedsSignIn),
            Some(_) => Err(Problem::Unsupported),
        }
    }

    /// Waits until the user has allowed it in the browser. `Ok(false)` after [`Self::cancel`].
    pub fn sign_in(&self, open: &dyn Fn(&str) -> bool) -> Result<bool, Problem> {
        let turn = self.turn.load(Ordering::Acquire);
        let (key, _) = self.key().ok_or(Problem::NeedsSignIn)?;
        let answer = self.call("auth.getToken", Vec::new(), false)?;
        let token = answer["token"]
            .as_str()
            .filter(|token| token.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)));
        let token = token.ok_or(Problem::Unsupported)?;
        if !open(&format!("{}?api_key={key}&token={token}", self.places.allow)) {
            return Err(Problem::Unsupported);
        }
        // Last.fm calls nobody back, so it is asked now and then, for ten minutes.
        for _ in 0..200 {
            let mut waited = Duration::ZERO;
            while waited < self.places.pace {
                let step = self.places.pace.min(Duration::from_millis(100));
                thread::sleep(step);
                waited += step;
                if self.turn.load(Ordering::Acquire) != turn {
                    return Ok(false);
                }
            }
            match self.call("auth.getSession", vec![("token".into(), token.into())], false) {
                Ok(answer) => {
                    let session = &answer["session"];
                    let lasting = session["key"].as_str().ok_or(Problem::Unsupported)?;
                    if !self.vault.write(SESSION, lasting) {
                        return Err(Problem::Unsupported);
                    }
                    self.vault.write(NAME, session["name"].as_str().unwrap_or_default());
                    return Ok(true);
                }
                // Not decided yet, or out of reach for a moment.
                Err(Problem::NeedsSignIn | Problem::Offline) => {}
                Err(other) => return Err(other),
            }
        }
        Ok(false)
    }

    /// "Listening now". Worth nothing later, so a failure is only told and not repeated.
    pub fn now(&self, song: &Heard) -> Result<(), Problem> {
        let mut fields = vec![("track".into(), song.title.clone()), ("artist".into(), song.artist.clone())];
        if !song.album.is_empty() {
            fields.push(("album".into(), song.album.clone()));
        }
        if song.seconds > 0 {
            fields.push(("duration".into(), song.seconds.to_string()));
        }
        self.call("track.updateNowPlaying", fields, true).map(|_| ())
    }

    /// The song counts as heard. What cannot be told now waits in a file.
    pub fn add(&self, song: Heard) -> Result<(), Problem> {
        let newest = song.began;
        {
            let mut waiting = self.waiting();
            waiting.push_back(song);
            waiting.retain(|song| song.began + OLDEST > newest);
            while waiting.len() > MOST_WAITING {
                waiting.pop_front();
            }
        }
        let sent = self.send();
        self.save();
        sent
    }

    fn waiting(&self) -> MutexGuard<'_, VecDeque<Heard>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn send(&self) -> Result<(), Problem> {
        loop {
            let batch: Vec<Heard> = self.waiting().iter().take(BATCH).cloned().collect();
            if batch.is_empty() {
                return Ok(());
            }
            let mut fields = Vec::new();
            for (at, song) in batch.iter().enumerate() {
                let mut add = |name: &str, value: String| fields.push((format!("{name}[{at}]"), value));
                add("track", song.title.clone());
                add("artist", song.artist.clone());
                add("timestamp", song.began.to_string());
                if !song.album.is_empty() {
                    add("album", song.album.clone());
                }
                if song.seconds > 0 {
                    add("duration", song.seconds.to_string());
                }
            }
            match self.call("track.scrobble", fields, true) {
                // What Last.fm cannot read now it cannot read tomorrow either.
                Ok(_) | Err(Problem::Unsupported) => drop(self.waiting().drain(..batch.len())),
                Err(other) => return Err(other),
            }
        }
    }

    fn save(&self) {
        let Some(path) = &self.file else { return };
        let waiting = self.waiting();
        if waiting.is_empty() {
            // Mostly there is none.
            let _ = fs::remove_file(path);
            return;
        }
        let all: Vec<Value> = waiting
            .iter()
            .map(|s| json!({ "title": s.title, "artist": s.artist, "album": s.album, "seconds": s.seconds, "began": s.began }))
            .collect();
        drop(waiting);
        let new = path.with_extension("new");
        if fs::write(&new, Value::from(all).to_string()).is_ok() {
            let _ = fs::rename(new, path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_as_last_fm_wants_it() {
        let fields = [("method", "auth.getSession"), ("api_key", "xxxxxxxxxx"), ("token", "yyyyyy")];
        let fields = fields.map(|(name, value)| (name.to_owned(), value.to_owned()));
        let sum: String = Md5::digest(b"api_keyxxxxxxxxxxmethodauth.getSessiontokenyyyyyyilovecher")
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(signature(&fields, "ilovecher"), sum);
    }
}
