//! The user's own playlists and liked songs, over Google's official interface.
//!
//! The user signs in on Google's page in their own browser. Melofy receives a permission to read
//! from there and nothing else: no password, no cookie. The interface has documentation:
//! <https://developers.google.com/youtube/v3/docs>. It does not tell what somebody has played.

use std::collections::HashMap;
use std::fmt;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use melofy_api::Vault;
use melofy_content::text::clean;
use melofy_net::{Address, HttpClient, NetError};
use melofy_provider_api::{Item, ItemId, ItemKind, Page, ProviderError};
use serde_json::Value;
use sha2::{Digest, Sha256};
use url::Url;
use url::form_urlencoded::Serializer;

use super::{MAX_ITEMS, is_plain};
use crate::reason::reason;

const AUTHORIZE: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN: &str = "https://oauth2.googleapis.com/token";
const REVOKE: &str = "https://oauth2.googleapis.com/revoke";
const DATA: &str = "https://www.googleapis.com/youtube/v3";
/// Reading only. Melofy cannot change or delete anything with it.
const SCOPE: &str = "https://www.googleapis.com/auth/youtube.readonly";
/// The playlist in which YouTube keeps everything with a thumb up.
const LIKED: &str = "LL";
/// YouTube's number for music among its kinds of videos.
const MUSIC: &str = "10";
/// As many as the interface sends at a time.
const PAGE: usize = 50;
const MAX_ANSWER: usize = 4 * 1024 * 1024;
/// Time for a password, a second factor and Google's questions.
const PATIENCE: Duration = Duration::from_secs(10 * 60);
/// A permission is renewed a little before it ends.
const EARLY: Duration = Duration::from_secs(60);

/// Names in the vault.
const KEY: &str = "google key";
const PERMISSION: &str = "google permission";
const NAME: &str = "google name";

/// Where Google is. Tests have a server of their own.
#[derive(Clone)]
pub struct Places {
    pub authorize: String,
    pub token: String,
    pub revoke: String,
    pub data: String,
}

impl Default for Places {
    fn default() -> Self {
        Self { authorize: AUTHORIZE.into(), token: TOKEN.into(), revoke: REVOKE.into(), data: DATA.into() }
    }
}

pub struct GoogleAccount {
    client: HttpClient,
    vault: Arc<dyn Vault>,
    places: Places,
    /// For the next minutes. The lasting permission stays in the vault.
    current: Mutex<Option<(String, Instant)>>,
    /// Raised to end a sign-in that waits, and at each sign-out.
    turn: AtomicU64,
    /// Where the next page of each list begins.
    pages: Mutex<HashMap<(String, usize), String>>,
}

impl fmt::Debug for GoogleAccount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("GoogleAccount(..)")
    }
}

impl GoogleAccount {
    /// Does not connect.
    pub fn new(client: HttpClient, vault: Arc<dyn Vault>) -> Self {
        Self::at(client, vault, Places::default())
    }

    pub fn at(client: HttpClient, vault: Arc<dyn Vault>, places: Places) -> Self {
        Self { client, vault, places, current: Mutex::default(), turn: AtomicU64::new(0), pages: Mutex::default() }
    }

    fn key(&self) -> Option<(String, String)> {
        let key = self.vault.read(KEY)?;
        let (id, secret) = key.split_once('\n')?;
        Some((id.into(), secret.into()))
    }

    pub fn has_key(&self) -> bool {
        self.key().is_some()
    }

    /// False if the texts cannot be a key.
    pub fn set_key(&self, id: &str, secret: &str) -> bool {
        let (id, secret) = (id.trim(), secret.trim());
        let sign = |b: u8| b.is_ascii_alphanumeric() || b"-_.".contains(&b);
        if !id.ends_with(".apps.googleusercontent.com") || !id.bytes().chain(secret.bytes()).all(sign) {
            return false;
        }
        self.vault.write(KEY, &format!("{id}\n{secret}"))
    }

    pub fn forget_key(&self) {
        self.sign_out();
        self.vault.forget(KEY);
    }

    pub fn is_signed_in(&self) -> bool {
        self.vault.read(PERMISSION).is_some()
    }

    pub fn name(&self) -> String {
        self.vault.read(NAME).unwrap_or_default()
    }

    /// Ends a [`Self::sign_in`] that waits on another thread.
    pub fn cancel(&self) {
        self.turn.fetch_add(1, Ordering::AcqRel);
    }

    /// Waits until the user has decided in the browser. `open` shows them a page. `Ok(false)`
    /// after [`Self::cancel`], or when nobody has come for ten minutes.
    pub fn sign_in(&self, open: &dyn Fn(&str) -> bool) -> Result<bool, ProviderError> {
        let turn = self.turn.load(Ordering::Acquire);
        let (id, secret) = self.key().ok_or(ProviderError::NeedsSignIn)?;
        // Only this computer can reach it. The number of the port is any that is free.
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|_| ProviderError::Unsupported)?;
        let port = listener.local_addr().map_err(|_| ProviderError::Unsupported)?.port();
        listener.set_nonblocking(true).map_err(|_| ProviderError::Unsupported)?;
        let back = format!("http://127.0.0.1:{port}");
        // The verifier proves that the answer is used by the program that asked (RFC 7636); the
        // state proves that the answer belongs to this question.
        let (verifier, state) = (random()?, random()?);
        let challenge = base64(&Sha256::digest(verifier.as_bytes()));
        let question = Serializer::new(String::new())
            .extend_pairs([
                ("client_id", id.as_str()),
                ("redirect_uri", &back),
                ("response_type", "code"),
                ("scope", SCOPE),
                ("code_challenge", &challenge),
                ("code_challenge_method", "S256"),
                ("state", &state),
                ("access_type", "offline"),
                // Otherwise Google leaves out the lasting permission for somebody it knows already.
                ("prompt", "consent"),
            ])
            .finish();
        if !open(&format!("{}?{question}", self.places.authorize)) {
            return Err(ProviderError::Unsupported);
        }
        let going = || self.turn.load(Ordering::Acquire) == turn;
        let Some(code) = wait_for(&listener, &state, &going)? else { return Ok(false) };
        let answer = self.ask(&[
            ("client_id", &id),
            ("client_secret", &secret),
            ("code", &code),
            ("code_verifier", &verifier),
            ("grant_type", "authorization_code"),
            ("redirect_uri", &back),
        ])?;
        let lasting = answer["refresh_token"].as_str().ok_or(ProviderError::NotPermitted)?.to_owned();
        // On Google's page one can go on without giving the permission itself.
        if !answer["scope"].as_str().is_some_and(|scopes| scopes.split(' ').any(|scope| scope == SCOPE)) {
            return Err(ProviderError::NotPermitted);
        }
        self.keep(&answer)?;
        if !going() {
            return Ok(false);
        }
        let channel = self.data("channels", &[("part", "snippet"), ("mine", "true")])?;
        let name = channel["items"][0]["snippet"]["title"].as_str().and_then(clean).unwrap_or_default();
        if !self.vault.write(PERMISSION, &lasting) {
            return Err(ProviderError::Unsupported);
        }
        self.vault.write(NAME, &name);
        Ok(true)
    }

    pub fn sign_out(&self) {
        self.cancel();
        *lock(&self.current) = None;
        lock(&self.pages).clear();
        if let Some(lasting) = self.vault.read(PERMISSION) {
            self.vault.forget(PERMISSION);
            self.vault.forget(NAME);
            // If this fails the permission is gone here all the same; the user can also take it
            // back on the page of their Google account.
            let _ =
                self.client.post_form(&Address::new(self.places.revoke.clone()), &[("token", &lasting)], MAX_ANSWER);
        }
    }

    fn ask(&self, fields: &[(&str, &str)]) -> Result<Value, ProviderError> {
        let answer = self.client.post_form(&Address::new(self.places.token.clone()), fields, MAX_ANSWER);
        let answer = answer.map_err(|error| match error {
            // A wrong key, or a permission that was taken back or has ended.
            NetError::Status(400 | 401) => ProviderError::NeedsSignIn,
            other => reason(other),
        })?;
        serde_json::from_slice(&answer.bytes).map_err(|_| ProviderError::Unsupported)
    }

    fn keep(&self, answer: &Value) -> Result<String, ProviderError> {
        let token = answer["access_token"].as_str().ok_or(ProviderError::Unsupported)?;
        let time = Duration::from_secs(answer["expires_in"].as_u64().unwrap_or(0).min(24 * 60 * 60));
        *lock(&self.current) = Some((token.into(), Instant::now() + time.saturating_sub(EARLY)));
        Ok(token.into())
    }

    /// Held for the whole renewal, so that several lists do not ask for one each.
    fn token(&self) -> Result<String, ProviderError> {
        if let Some((token, end)) = &*lock(&self.current)
            && Instant::now() < *end
        {
            return Ok(token.clone());
        }
        let (id, secret) = self.key().ok_or(ProviderError::NeedsSignIn)?;
        let lasting = self.vault.read(PERMISSION).ok_or(ProviderError::NeedsSignIn)?;
        let answer = self.ask(&[
            ("client_id", &id),
            ("client_secret", &secret),
            ("refresh_token", &lasting),
            ("grant_type", "refresh_token"),
        ]);
        if answer == Err(ProviderError::NeedsSignIn) {
            self.vault.forget(PERMISSION);
        }
        self.keep(&answer?)
    }

    fn data(&self, method: &str, parameters: &[(&str, &str)]) -> Result<Value, ProviderError> {
        let question = Serializer::new(String::new()).extend_pairs(parameters).finish();
        let mut address = Address::new(format!("{}/{method}?{question}", self.places.data));
        let mut ask = |token: String| {
            address.headers = vec![("Authorization".into(), format!("Bearer {token}"))];
            self.client.get(&address, MAX_ANSWER)
        };
        let mut answer = ask(self.token()?);
        if matches!(answer, Err(NetError::Status(401))) {
            // Ended before its time. The lasting permission tells whether the user is still signed in.
            *lock(&self.current) = None;
            answer = ask(self.token()?);
        }
        let answer = answer.map_err(|error| match error {
            NetError::Status(401) => ProviderError::NeedsSignIn,
            // Mostly the questions of this day are used up; Google counts them for each key.
            NetError::Status(403) => ProviderError::Busy { retry_after: None },
            other => reason(other),
        })?;
        serde_json::from_slice(&answer.bytes).map_err(|_| ProviderError::Unsupported)
    }

    /// One page of a list, and the place of the next one.
    fn page(
        &self,
        method: &str,
        list: &str,
        fixed: &[(&str, &str)],
        offset: usize,
    ) -> Result<(Value, Option<usize>), ProviderError> {
        let known = |offset: usize| lock(&self.pages).get(&(list.to_owned(), offset)).cloned();
        let place = if offset == 0 { String::new() } else { known(offset).ok_or(ProviderError::NotFound)? };
        let size = PAGE.to_string();
        let mut parameters = vec![("maxResults", size.as_str())];
        parameters.extend(fixed);
        if !place.is_empty() {
            parameters.push(("pageToken", &place));
        }
        let answer = self.data(method, &parameters)?;
        let next = answer["nextPageToken"].as_str().filter(|_| offset + PAGE < MAX_ITEMS).map(|token| {
            lock(&self.pages).insert((list.to_owned(), offset + PAGE), token.to_owned());
            offset + PAGE
        });
        Ok((answer, next))
    }

    /// The user's own playlists. Begin at 0 and go on with [`Page::next`].
    pub fn playlists(&self, offset: usize) -> Result<Page, ProviderError> {
        let fixed = [("part", "snippet,contentDetails"), ("mine", "true")];
        let (answer, next) = self.page("playlists", "", &fixed, offset)?;
        let items = answer["items"].as_array().into_iter().flatten().filter_map(playlist).collect();
        Ok(Page { items, next })
    }

    /// The songs of one of the user's own playlists, named as in [`Self::playlists`].
    pub fn songs(&self, playlist: &str, offset: usize) -> Result<Page, ProviderError> {
        if !is_plain(playlist) {
            return Err(ProviderError::NotFound);
        }
        self.rows(playlist, offset, false)
    }

    /// YouTube keeps liked songs and liked videos in one list. Only the music is given out.
    pub fn liked(&self, offset: usize) -> Result<Page, ProviderError> {
        self.rows(LIKED, offset, true)
    }

    fn rows(&self, list: &str, offset: usize, music: bool) -> Result<Page, ProviderError> {
        let fixed = [("part", "contentDetails"), ("playlistId", list)];
        let (answer, next) = self.page("playlistItems", list, &fixed, offset)?;
        let videos: Vec<&str> = answer["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|row| row["contentDetails"]["videoId"].as_str().filter(|id| is_plain(id)))
            .collect();
        if videos.is_empty() {
            return Ok(Page { items: Vec::new(), next });
        }
        // The list itself says neither how long a song is nor whether it is one. Videos that were
        // deleted or made private are missing in this answer.
        let ids = videos.join(",");
        let answer = self.data("videos", &[("part", "snippet,contentDetails"), ("maxResults", "50"), ("id", &ids)])?;
        let about: HashMap<&str, &Value> = answer["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|video| Some((video["id"].as_str()?, video)))
            .collect();
        let found = videos.iter().filter_map(|id| about.get(id));
        let items = found.filter(|video| !music || video["snippet"]["categoryId"] == MUSIC).filter_map(|v| song(v));
        Ok(Page { items: items.collect(), next })
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn playlist(row: &Value) -> Option<Item> {
    let id = row["id"].as_str().filter(|id| is_plain(id))?;
    let count = row["contentDetails"]["itemCount"].as_u64().unwrap_or(0);
    Some(Item {
        id: ItemId::new(format!("own:{id}")),
        kind: ItemKind::Playlist,
        title: row["snippet"]["title"].as_str().and_then(clean)?,
        artist: Some(if count == 1 { "1 song".into() } else { format!("{count} songs") }),
        album: None,
        track_number: None,
        duration: None,
        artwork: picture(&row["snippet"]).filter(|_| count > 0),
        explicit: false,
    })
}

fn song(video: &Value) -> Option<Item> {
    let about = &video["snippet"];
    // YouTube makes a channel "Artist - Topic" for music that comes from a label.
    let channel = about["channelTitle"].as_str().and_then(clean);
    let artist = channel.map(|name| name.strip_suffix(" - Topic").unwrap_or(&name).to_owned());
    let details = &video["contentDetails"];
    Some(Item {
        id: ItemId::new(format!("song:{}", video["id"].as_str()?)),
        kind: ItemKind::Track,
        title: about["title"].as_str().and_then(clean)?,
        artist,
        album: None,
        track_number: None,
        duration: details["duration"].as_str().and_then(length),
        artwork: picture(about),
        explicit: details["contentRating"]["ytRating"] == "ytAgeRestricted",
    })
}

/// The one without black bars that every video has.
fn picture(about: &Value) -> Option<ItemId> {
    Some(ItemId::new(format!("cover:{}", about["thumbnails"]["medium"]["url"].as_str()?)))
}

/// ISO 8601, for example `PT1H2M3S`. A live stream has `P0D`.
fn length(text: &str) -> Option<Duration> {
    let (mut seconds, mut number, mut time) = (0_u64, 0_u64, false);
    for sign in text.strip_prefix('P')?.chars() {
        let unit = match sign {
            '0'..='9' => {
                number = number.checked_mul(10)?.checked_add(u64::from(sign as u8 - b'0'))?;
                continue;
            }
            'T' => {
                time = true;
                continue;
            }
            'D' => 86_400,
            'H' => 3_600,
            'M' if time => 60,
            'S' => 1,
            _ => return None,
        };
        seconds = seconds.checked_add(number.checked_mul(unit)?)?;
        number = 0;
    }
    (seconds > 0).then(|| Duration::from_secs(seconds))
}

fn random() -> Result<String, ProviderError> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|_| ProviderError::Unsupported)?;
    Ok(base64(&bytes))
}

/// For addresses, without padding (RFC 4648, section 5).
fn base64(bytes: &[u8]) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut text = String::new();
    for part in bytes.chunks(3) {
        let bits = part.iter().fold(0_u32, |bits, byte| bits << 8 | u32::from(*byte)) << (8 * (3 - part.len()));
        (0..=part.len()).for_each(|at| text.push(char::from(SIGNS[(bits >> (18 - 6 * at)) as usize & 63])));
    }
    text
}

/// Waits for the browser to come back with an answer. `None` if the time is over or nobody waits
/// any more.
fn wait_for(listener: &TcpListener, state: &str, going: &dyn Fn() -> bool) -> Result<Option<String>, ProviderError> {
    let end = Instant::now() + PATIENCE;
    while going() && Instant::now() < end {
        let Ok((mut browser, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(200));
            continue;
        };
        // Browsers also open connections that they never use.
        let _ = browser.set_nonblocking(false);
        let _ = browser.set_read_timeout(Some(Duration::from_secs(2)));
        let mut line = String::new();
        if BufReader::new((&mut browser).take(8 * 1024)).read_line(&mut line).is_err() {
            continue;
        }
        let answer = line.split(' ').nth(1).and_then(|path| Url::parse("http://127.0.0.1").ok()?.join(path).ok());
        let fields: HashMap<String, String> =
            answer.map(|url| url.query_pairs().into_owned().collect()).unwrap_or_default();
        // Anything else is not the answer to our question, for example the browser's search for an icon.
        if fields.get("state").map(String::as_str) != Some(state) {
            let _ = browser.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            continue;
        }
        let code = fields.get("code").cloned();
        let text = if code.is_some() {
            "You can close this page and go back to Melofy."
        } else {
            "Melofy was not given the permission. You can close this page."
        };
        let page = format!(
            "<!doctype html><meta charset=utf-8><title>Melofy</title>\
             <body style=\"font:18px system-ui;display:grid;place-items:center;height:90vh\"><p>{text}</p>"
        );
        let _ = write!(
            browser,
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
             Referrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{page}",
            page.len()
        );
        return code.map(Some).ok_or(ProviderError::NotPermitted);
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths() {
        let seconds = |text| length(text).map(|time| time.as_secs());
        assert_eq!(seconds("PT3M20S"), Some(200));
        assert_eq!(seconds("P1DT1H2M3S"), Some(90_123));
        for bad in ["", "P0D", "3M", "PT3X", "PT99999999999999999999S"] {
            assert_eq!(seconds(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_challenge_of_the_standard() {
        // RFC 7636, appendix B.
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(base64(&Sha256::digest(verifier.as_bytes())), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert_eq!([&b"f"[..], b"fo", b"foo", b""].map(base64), ["Zg", "Zm8", "Zm9v", ""]);
    }
}
