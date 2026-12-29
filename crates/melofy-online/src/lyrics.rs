//! Lyrics from LRCLIB (<https://lrclib.net>), an open collection that every program may ask without
//! a key. It finds by words, so a good part of the work is to tell the same song from another one.

use std::cmp::Reverse;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use melofy_api::{Lyrics, Problem, SongId, Timing};
use melofy_content::{lyrics, lyricsfile, text::fold};
use melofy_net::{Address, HttpClient, NetError};
use serde_json::Value;
use url::Url;

const SERVICE: &str = "https://lrclib.net/api";
/// Twenty answers with word times have about 1 MB.
const MAX_ANSWER: usize = 8 * 1024 * 1024;
/// Another length means another recording, whose times do not fit.
const SAME_LENGTH: f64 = 3.0;
/// Below this, lengths differ by rounding and by the silence at the end.
const NEAR: f64 = 1.5;
/// After a refusal without a time.
const QUIET: Duration = Duration::from_secs(5 * 60);
/// Songs whose lyrics stay in memory, for going back and for repeating.
const REMEMBERED: usize = 16;

pub struct Lrclib {
    client: HttpClient,
    service: String,
    /// Asked for less: nothing is asked until then.
    quiet: Mutex<Option<Instant>>,
}

impl Lrclib {
    /// Does not connect.
    pub fn new(client: HttpClient) -> Self {
        Self::at(client, SERVICE)
    }

    /// For tests, with a server of their own.
    pub fn at(client: HttpClient, service: &str) -> Self {
        Self { client, service: service.into(), quiet: Mutex::default() }
    }

    /// Lyrics without lines mean that nobody sings in this song.
    pub fn find(&self, title: &str, artist: &str, length: Duration) -> Result<Option<Lyrics>, Problem> {
        for (title, artist) in questions(title, artist) {
            let hits = self.search(&title, &artist)?;
            let found = best(&hits, &title, &artist, length.as_secs_f64());
            if found.is_some() {
                return Ok(found);
            }
        }
        Ok(None)
    }

    fn search(&self, title: &str, artist: &str) -> Result<Vec<Value>, Problem> {
        if locked(&self.quiet).is_some_and(|until| Instant::now() < until) {
            return Err(Problem::Busy);
        }
        let mut url = Url::parse(&format!("{}/search", self.service)).map_err(|_| Problem::Unsupported)?;
        url.query_pairs_mut().append_pair("track_name", title).append_pair("artist_name", artist);
        let answer = self.client.get(&Address::new(url), MAX_ANSWER).map_err(|error| match error {
            NetError::Busy { retry_after } => {
                *locked(&self.quiet) = Some(Instant::now() + retry_after.unwrap_or(QUIET));
                Problem::Busy
            }
            NetError::Offline | NetError::TimedOut | NetError::Tls | NetError::Status(500..=599) => Problem::Offline,
            NetError::Status(401 | 403) => Problem::NotPermitted,
            _ => Problem::Unsupported,
        })?;
        serde_json::from_slice(&answer.bytes).map_err(|_| Problem::Unsupported)
    }
}

/// The lyrics of the last songs, and whether anybody may look for more.
#[derive(Default)]
pub struct Remembered {
    pub on: AtomicBool,
    songs: Mutex<VecDeque<(SongId, Option<Arc<Lyrics>>)>>,
    problem: Mutex<Option<(SongId, Problem)>>,
}

impl Remembered {
    /// What is known of the song, or else what `look` finds. A failure is not remembered as "none".
    pub fn of(&self, song: SongId, look: impl FnOnce() -> Result<Option<Lyrics>, Problem>) -> Option<Arc<Lyrics>> {
        if !self.on.load(Ordering::Acquire) {
            return None;
        }
        if let Some((_, known)) = locked(&self.songs).iter().find(|(id, _)| *id == song) {
            return known.clone();
        }
        let found = look();
        *locked(&self.problem) = found.as_ref().err().map(|problem| (song, *problem));
        let found = found.ok()?.map(Arc::new);
        let mut songs = locked(&self.songs);
        songs.retain(|(id, _)| *id != song);
        songs.push_back((song, found.clone()));
        while songs.len() > REMEMBERED {
            songs.pop_front();
        }
        found
    }

    pub fn problem(&self, song: SongId) -> Option<Problem> {
        locked(&self.problem).filter(|(id, _)| *id == song).map(|(_, problem)| problem)
    }
}

fn locked<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Title and artist as they are asked for, the most exact first.
fn questions(title: &str, artist: &str) -> Vec<(String, String)> {
    let plain = plain_title(title);
    let whole = artist.trim().trim_end_matches(" - Topic").to_owned();
    if plain.is_empty() || whole.is_empty() {
        return Vec::new();
    }
    let first = |artist: &str| artists(artist).into_iter().next().unwrap_or_default();
    let mut all = vec![(plain.clone(), whole.clone()), (plain, first(&whole))];
    // The name of a video: "Artist - Title".
    if let Some((left, right)) = title.split_once(" - ") {
        all.push((plain_title(right), first(left)));
    }
    all.retain(|(title, artist)| !key(title).is_empty() && !key(artist).is_empty());
    all.dedup();
    all
}

/// The lyrics that fit best. Without a hit of the same length only the text is taken.
fn best(hits: &[Value], title: &str, artist: &str, length: f64) -> Option<Lyrics> {
    let (title, singers) = (key(&plain_title(title)), names(artist));
    let same = |hit: &&Value| {
        let (track, by) = (hit["trackName"].as_str(), hit["artistName"].as_str());
        track.is_some_and(|track| key(&plain_title(track)) == title)
            && by.is_some_and(|by| key(by) == key(artist) || names(by).iter().any(|name| singers.contains(name)))
    };
    let off = |hit: &Value| (hit["duration"].as_f64().unwrap_or(f64::MAX) - length).abs();
    let timed = |hit: &Value| off(hit) <= SAME_LENGTH;
    let mut fitting: Vec<&Value> = hits.iter().filter(same).collect();
    // `sort_by_key` keeps the order of the service among equals.
    fitting.sort_by_key(|hit| {
        let synced = timed(hit) && !filled(&hit["syncedLyrics"]).is_empty();
        let words = synced && hit["hasWordSync"] == true;
        (Reverse(synced), off(hit) > NEAR, Reverse(words), (off(hit).min(1e6) * 1000.0) as u64)
    });
    if fitting.iter().any(|hit| timed(hit) && hit["instrumental"] == true)
        && fitting.iter().all(|hit| filled(&hit["plainLyrics"]).is_empty())
    {
        return Some(Lyrics::default());
    }
    let read = |hit: &&Value| {
        let words = || lyricsfile::parse(filled(&hit["lyricsfile"])).filter(|lyrics| lyrics.timing == Timing::Word);
        let lines = || lyrics::parse(filled(&hit["syncedLyrics"]).as_bytes());
        let text = || lyrics::parse(filled(&hit["plainLyrics"]).as_bytes()).map(untimed);
        if timed(hit) { words().or_else(lines).or_else(text) } else { text() }
    };
    let found = fitting.iter().find_map(read)?;
    Some(Lyrics { source: "LRCLIB".into(), ..found })
}

fn filled(value: &Value) -> &str {
    value.as_str().unwrap_or_default().trim()
}

/// Times that stand in the plain text belong to who knows which recording.
fn untimed(mut lyrics: Lyrics) -> Lyrics {
    lyrics.timing = Timing::None;
    lyrics.lines.iter_mut().for_each(|line| line.words.clear());
    lyrics
}

/// Letters and digits only, for comparing.
pub fn key(text: &str) -> String {
    fold(text).chars().filter(|c| c.is_alphanumeric()).collect()
}

pub fn names(artist: &str) -> Vec<String> {
    artists(artist).iter().map(|name| key(name)).filter(|name| !name.is_empty()).collect()
}

/// "A, B & C feat. D" are four.
pub fn artists(text: &str) -> Vec<String> {
    let mut parts = vec![String::new()];
    for word in text.split_whitespace() {
        let plain = word.trim_matches(['(', ')', '[', ']', '.']).to_lowercase();
        if matches!(plain.as_str(), "&" | "x" | "×" | "+" | "/" | "•" | "and" | "feat" | "ft" | "featuring" | "with")
        {
            parts.push(String::new());
            continue;
        }
        let mut pieces = word.split([',', ';', '/']);
        let mut add = |piece: &str| {
            let last = parts.last_mut().expect("begins with one");
            if !last.is_empty() && !piece.is_empty() {
                last.push(' ');
            }
            last.push_str(piece);
        };
        add(pieces.next().unwrap_or_default());
        for piece in pieces {
            parts.push(piece.into());
        }
    }
    parts.retain(|part| !part.trim().is_empty());
    parts
}

/// Words in brackets, or after a dash, that say nothing about how the song is sung.
const EXTRAS: [&str; 22] = [
    "feat",
    "ft",
    "featuring",
    "with",
    "prod",
    "from",
    "official",
    "audio",
    "video",
    "lyric",
    "lyrics",
    "lyrical",
    "remaster",
    "remastered",
    "explicit",
    "clean",
    "visualizer",
    "visualiser",
    "bonus",
    "full",
    "hd",
    "4k",
];
/// These make another recording of it, whatever else is said.
const VERSIONS: [&str; 25] = [
    "remix",
    "live",
    "acoustic",
    "slowed",
    "reverb",
    "sped",
    "nightcore",
    "version",
    "instrumental",
    "karaoke",
    "cover",
    "edit",
    "mix",
    "lofi",
    "lo",
    "demo",
    "unplugged",
    "reprise",
    "orchestral",
    "stripped",
    "female",
    "male",
    "piano",
    "duet",
    "session",
];

/// Both titles name the same kinds of recording, or none.
pub fn same_version(one: &str, other: &str) -> bool {
    let kinds = |title: &str| {
        let lower = title.to_lowercase();
        let mut found: Vec<_> = VERSIONS
            .iter()
            .filter(|word| lower.split(|c: char| !c.is_alphanumeric()).any(|part| part == **word))
            .collect();
        found.sort_unstable();
        found
    };
    kinds(one) == kinds(other)
}

/// The title without "(feat. Somebody)", "[Official Video]" and " - 2012 Remaster".
pub fn plain_title(title: &str) -> String {
    let extra = |part: &str| {
        let part = part.to_lowercase();
        let has = |list: &[&str]| part.split(|c: char| !c.is_alphanumeric()).any(|word| list.contains(&word));
        has(&EXTRAS) && !has(&VERSIONS)
    };
    let mut kept = String::with_capacity(title.len());
    let mut rest = title;
    while let Some(open) = rest.find(['(', '[']) {
        // The partner of this bracket; others can lie inside.
        let mut depth = 0;
        let partner = rest[open..].char_indices().find(|(_, c)| {
            depth += i32::from(matches!(c, '(' | '[')) - i32::from(matches!(c, ')' | ']'));
            depth == 0
        });
        let Some((end, _)) = partner else { break };
        let after = open + end + 1;
        kept.push_str(&rest[..open]);
        if !extra(&rest[open..after]) {
            kept.push_str(&rest[open..after]);
        }
        rest = &rest[after..];
    }
    kept.push_str(rest);
    // Services and films set such words behind a dash, video titles behind a line.
    for sign in [" - ", " | "] {
        while let Some((before, after)) = kept.rsplit_once(sign)
            && !before.trim().is_empty()
            && extra(after)
        {
            kept = before.into();
        }
    }
    let lower = kept.to_lowercase();
    // "Title feat. Somebody" without brackets.
    for word in [" feat. ", " ft. ", " feat ", " ft "] {
        if let Some(at) = lower.find(word).filter(|at| lower.len() == kept.len() && kept.is_char_boundary(*at)) {
            kept.truncate(at);
            break;
        }
    }
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn titles_without_what_is_only_added() {
        for (title, plain) in [
            ("Low Tide (feat. Somebody)", "Low Tide"),
            ("Low Tide (From \"The Ferry (2019)\")", "Low Tide"),
            ("Low Tide [Official Video] (Remastered 2011)", "Low Tide"),
            ("Low Tide - 2012 Remaster", "Low Tide"),
            ("Low Tide | Official Audio", "Low Tide"),
            ("Low Tide ft. Somebody", "Low Tide"),
            ("(I Saw) The Ferry", "(I Saw) The Ferry"),
            ("Low Tide (Live)", "Low Tide (Live)"),
            ("Low Tide - Acoustic Version", "Low Tide - Acoustic Version"),
            ("Low Tide (Official Remix)", "Low Tide (Official Remix)"),
            ("Low Tide (feat", "Low Tide (feat"),
            ("Kaise Hua - Film Song", "Kaise Hua - Film Song"),
            ("ज्वार (from the film)", "ज्वार"),
        ] {
            assert_eq!(plain_title(title), plain, "{title}");
        }
    }

    #[test]
    fn artists_one_by_one() {
        assert_eq!(artists("Ann Bell, Harbour Static & Bo feat. Cy"), ["Ann Bell", "Harbour Static", "Bo", "Cy"]);
        assert_eq!(artists("Ann Bell/Bo"), ["Ann Bell", "Bo"]);
        assert_eq!(artists("Alexandra"), ["Alexandra"]);
        assert!(artists(" , ").is_empty());
        let asked = questions("Ann - Low Tide (Official Video)", "Harbour Records");
        assert_eq!(asked.last().unwrap(), &("Low Tide".into(), "Ann".into()));
        assert_eq!(questions("Low Tide", "Ann").len(), 1);
        assert!(questions("Low Tide", "").is_empty());
    }

    fn hit(title: &str, artist: &str, seconds: f64, text: &str) -> Value {
        json!({ "trackName": title, "artistName": artist, "duration": seconds, "instrumental": false,
            "plainLyrics": text, "syncedLyrics": format!("[00:01.00]{text}"), "hasWordSync": false })
    }

    #[test]
    fn the_same_song_and_not_another_one() {
        let hits = [
            hit("Low Tide (Live)", "Ann Bell", 200.0, "live"),
            hit("Low Tide", "Somebody Else", 200.0, "other"),
            hit("Low Tide", "Ann Bell", 260.0, "long"),
            hit("Low tide (feat. Bo)", "ANN BELL; Bo", 202.5, "far"),
            hit("Low Tide", "Ann Bell, Bo", 200.6, "near"),
        ];
        let of = |hits: &[Value], length| best(hits, "Low Tide", "Ann Bell & Cy", length);
        let found = of(&hits, 200.0).unwrap();
        assert_eq!((found.timing, found.lines[0].text.as_str(), &*found.source), (Timing::Line, "near", "LRCLIB"));
        // Of another length: the words are right, the times are not.
        let found = of(&hits, 230.0).unwrap();
        assert_eq!((found.timing, found.lines.len()), (Timing::None, 1));
        assert_eq!(of(&hits[..2], 200.0), None);
    }

    #[test]
    fn word_times_are_taken_where_they_can_be_read() {
        let mut words = hit("Low Tide", "Ann", 201.0, "low tide");
        words["hasWordSync"] = true.into();
        words["lyricsfile"] = "lines:\n- text: low tide\n  start_ms: 1000\n  words:\n  - text: 'low '\n    start_ms: 1000\n  - text: tide\n    start_ms: 1500\n".into();
        let hits = [hit("Low Tide", "Ann", 200.0, "lines"), words.clone()];
        assert_eq!(best(&hits, "Low Tide", "Ann", 200.0).unwrap().timing, Timing::Word);
        words["lyricsfile"] = "lines: &a".into();
        let found = best(&[words], "Low Tide", "Ann", 200.0).unwrap();
        assert_eq!((found.timing, found.lines[0].text.as_str()), (Timing::Line, "low tide"));
    }

    #[test]
    fn songs_without_singing() {
        let hits = [json!({ "trackName": "Low Tide", "artistName": "Ann", "duration": 200, "instrumental": true })];
        assert!(best(&hits, "Low Tide", "Ann", 200.0).unwrap().lines.is_empty());
        assert_eq!(best(&hits, "Low Tide", "Ann", 300.0), None);
    }

    #[test]
    fn a_failure_is_asked_again_and_an_answer_is_not() {
        let known = Remembered::default();
        let song = SongId(1);
        assert_eq!(known.of(song, || panic!("nobody has allowed it")), None);
        known.on.store(true, Ordering::Release);
        assert_eq!(known.of(song, || Err(Problem::Offline)), None);
        assert_eq!((known.problem(song), known.problem(SongId(2))), (Some(Problem::Offline), None));
        assert!(known.of(song, || Ok(Some(Lyrics::default()))).is_some());
        assert_eq!(known.problem(song), None);
        assert!(known.of(song, || panic!("known already")).is_some());
    }
}
