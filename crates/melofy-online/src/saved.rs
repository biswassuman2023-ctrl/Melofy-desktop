//! Playlists that are kept on this computer, and how they come over from Spotify.
//!
//! Spotify gives everybody a copy of their data on request. Melofy reads the playlists and liked
//! songs in it, or the tables that other tools write, and looks for each song on YouTube Music. It
//! never signs in to Spotify. What is found so far is kept, so a long list can go on tomorrow.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use melofy_api::{Problem, Transfer};
use melofy_content::text::clean;
use melofy_provider_api::{Item, ProviderError};
use serde_json::{Value, json};

use crate::lyrics::{key, names, plain_title, same_version};
use crate::problem;

/// Larger files are not lists of songs.
const LARGEST: u64 = 64 * 1024 * 1024;
const MOST_LISTS: usize = 500;
const MOST_SONGS: usize = 10_000;
/// Found songs between two times of writing them down.
const STEP: usize = 25;
/// Between two questions, so that the service is not hurried.
const PACE: Duration = Duration::from_millis(150);
/// Another master or a silence at the end; more is another recording.
const SAME_LENGTH: u64 = 10;
/// Missing songs that are shown.
const SHOWN: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wanted {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Zero if unknown.
    pub seconds: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Row {
    /// Its lasting name.
    Found(String),
    Wanted(Wanted),
    Missing(Wanted),
}

#[derive(Clone, Debug)]
struct List {
    id: u32,
    title: String,
    rows: Vec<Row>,
}

#[derive(Default)]
struct Lists {
    all: Vec<List>,
    /// The last one that was deleted, and where it was.
    gone: Option<(usize, List)>,
    problem: Option<Problem>,
}

pub struct Saved {
    file: Option<PathBuf>,
    lists: Mutex<Lists>,
    running: AtomicBool,
    stop: AtomicBool,
}

fn row(value: &Value) -> Option<Row> {
    if let Some(name) = value.as_str() {
        return Some(Row::Found(name.into()));
    }
    let text = |name: &str| value[name].as_str().unwrap_or_default().to_owned();
    let wanted = Wanted {
        title: text("title"),
        artist: text("artist"),
        album: text("album"),
        seconds: value["seconds"].as_u64().unwrap_or(0),
    };
    let missing = value["missing"] == true;
    (!wanted.title.is_empty()).then_some(if missing { Row::Missing(wanted) } else { Row::Wanted(wanted) })
}

fn stored(row: &Row) -> Value {
    let (Row::Wanted(song) | Row::Missing(song)) = row else {
        let Row::Found(name) = row else { return Value::Null };
        return name.as_str().into();
    };
    let missing = matches!(row, Row::Missing(_));
    json!({ "title": song.title, "artist": song.artist, "album": song.album, "seconds": song.seconds, "missing": missing })
}

impl Saved {
    pub fn new(file: Option<PathBuf>) -> Self {
        let text = file.as_ref().and_then(|path| fs::read(path).ok());
        let all: Vec<Value> = text.and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_default();
        let list = |(at, value): (usize, &Value)| {
            let rows = value["songs"].as_array()?.iter().filter_map(row).collect();
            Some(List { id: at as u32, title: value["title"].as_str()?.into(), rows })
        };
        let all = all.iter().enumerate().filter_map(list).collect();
        Self {
            file,
            lists: Mutex::new(Lists { all, ..Lists::default() }),
            running: AtomicBool::new(false),
            stop: AtomicBool::new(false),
        }
    }

    fn lists(&self) -> MutexGuard<'_, Lists> {
        self.lists.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn save(&self) {
        let Some(path) = &self.file else { return };
        let all: Vec<Value> = self
            .lists()
            .all
            .iter()
            .map(|list| json!({ "title": list.title, "songs": list.rows.iter().map(stored).collect::<Vec<_>>() }))
            .collect();
        let new = path.with_extension("new");
        // Never half a file: the old one stays until the new one is complete.
        if fs::write(&new, Value::from(all).to_string()).is_ok() {
            let _ = fs::rename(new, path);
        }
    }

    /// Number, title and found songs of every list.
    pub fn overview(&self) -> Vec<(u32, String, usize)> {
        let found = |list: &List| list.rows.iter().filter(|row| matches!(row, Row::Found(_))).count();
        self.lists().all.iter().map(|list| (list.id, list.title.clone(), found(list))).collect()
    }

    /// Lasting names.
    pub fn songs(&self, id: u32) -> Vec<String> {
        let lists = self.lists();
        let rows = lists.all.iter().find(|list| list.id == id).map_or(&[][..], |list| &list.rows);
        rows.iter().filter_map(|row| if let Row::Found(name) = row { Some(name.clone()) } else { None }).collect()
    }

    pub fn forget(&self, id: u32) {
        let mut lists = self.lists();
        let Some(at) = lists.all.iter().position(|list| list.id == id) else { return };
        let list = lists.all.remove(at);
        lists.gone = Some((at, list));
        drop(lists);
        self.save();
    }

    pub fn undo(&self) {
        let mut lists = self.lists();
        let Some((at, list)) = lists.gone.take() else { return };
        let at = at.min(lists.all.len());
        lists.all.insert(at, list);
        drop(lists);
        self.save();
    }

    pub fn state(&self) -> Transfer {
        let lists = self.lists();
        let rows = || lists.all.iter().flat_map(|list| &list.rows);
        let missing = rows().filter_map(|row| match row {
            Row::Missing(song) => Some((song.title.clone(), song.artist.clone())),
            _ => None,
        });
        let missing_count = rows().filter(|row| matches!(row, Row::Missing(_))).count();
        Transfer {
            running: self.running.load(Ordering::Acquire),
            total: rows().count(),
            left: rows().filter(|row| matches!(row, Row::Wanted(_))).count(),
            missing: missing.take(SHOWN).collect(),
            missing_count,
            problem: lists.problem,
        }
    }

    /// The user has seen what was not found.
    pub fn drop_missing(&self) {
        self.lists().all.iter_mut().for_each(|list| list.rows.retain(|row| !matches!(row, Row::Missing(_))));
        self.save();
    }

    /// Reads the files of a folder. False if none of them is a list of songs.
    pub fn take(&self, folder: &Path) -> bool {
        let found = read_folder(folder);
        let mut lists = self.lists();
        lists.problem = found.is_empty().then_some(Problem::NotFound);
        for (title, songs) in found {
            // The same file once more is not a second playlist.
            let known = lists.all.iter().any(|list| list.title == title && list.rows.len() == songs.len());
            if known || lists.all.len() >= MOST_LISTS {
                continue;
            }
            let id = lists.all.iter().chain(lists.gone.iter().map(|(_, list)| list)).map(|list| list.id + 1).max();
            let rows = songs.into_iter().map(Row::Wanted).collect();
            lists.all.push(List { id: id.unwrap_or(0), title, rows });
        }
        let good = lists.problem.is_none();
        drop(lists);
        if good {
            self.save();
        }
        good
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Release);
    }

    /// Looks for the songs that are left, one after the other. `find` asks the service, and `named`
    /// gives a found song its lasting name. Returns at the end, after [`Self::stop`], or when the
    /// service does not answer.
    pub fn search(
        &self,
        find: impl Fn(&str) -> Result<Vec<Item>, ProviderError>,
        named: impl Fn(Item) -> Option<String>,
        changed: impl Fn(),
    ) {
        if self.running.swap(true, Ordering::AcqRel) {
            return;
        }
        self.stop.store(false, Ordering::Release);
        self.lists().problem = None;
        changed();
        let mut done = 0;
        while !self.stop.load(Ordering::Acquire) {
            let next = self.lists().all.iter().find_map(|list| {
                let left = |(at, row): (usize, &Row)| match row {
                    Row::Wanted(song) => Some((list.id, at, song.clone())),
                    _ => None,
                };
                list.rows.iter().enumerate().find_map(left)
            });
            let Some((id, at, song)) = next else { break };
            let result = match look_for(&song, &find) {
                Ok(found) => found.and_then(&named).map_or_else(|| Row::Missing(song.clone()), Row::Found),
                Err(error) => {
                    self.lists().problem = Some(problem(error));
                    break;
                }
            };
            {
                // The list can have been deleted in the meantime.
                let mut lists = self.lists();
                let row = lists.all.iter_mut().find(|list| list.id == id).and_then(|list| list.rows.get_mut(at));
                if let Some(row) = row.filter(|row| **row == Row::Wanted(song)) {
                    *row = result;
                }
            }
            done += 1;
            if done % STEP == 0 {
                self.save();
            }
            if done % 5 == 0 {
                changed();
            }
            std::thread::sleep(PACE);
        }
        self.save();
        self.running.store(false, Ordering::Release);
        changed();
    }
}

fn look_for(
    song: &Wanted,
    find: &impl Fn(&str) -> Result<Vec<Item>, ProviderError>,
) -> Result<Option<Item>, ProviderError> {
    let first = names_of(&song.artist).into_iter().next().unwrap_or_default();
    let mut questions = vec![format!("{} {first}", plain_title(&song.title))];
    // Rarely needed: the whole title and everybody who sings.
    questions.push(format!("{} {}", song.title, song.artist));
    questions.dedup();
    for question in questions {
        if let Some(found) = best(song, find(question.trim())?) {
            return Ok(Some(found));
        }
    }
    Ok(None)
}

fn names_of(artist: &str) -> Vec<String> {
    crate::lyrics::artists(artist)
}

/// "Idol" and "アイドル": nothing in the two titles can be compared.
fn other_script(one: &str, other: &str) -> bool {
    let latin = |text: &str| text.chars().filter(|sign| sign.is_alphabetic()).all(|sign| sign < '\u{250}');
    let strange =
        |text: &str| text.chars().any(char::is_alphabetic) && !text.chars().any(|sign| sign.is_ascii_alphabetic());
    latin(one) && strange(other) && !latin(other) || latin(other) && strange(one) && !latin(one)
}

/// The first that is surely the same song, the same title before a longer one.
fn best(song: &Wanted, found: Vec<Item>) -> Option<Item> {
    let (title, singers) = (key(&plain_title(&song.title)), names(&song.artist));
    let rank = |at: usize, item: &Item| {
        let by = names(item.artist.as_deref().unwrap_or_default());
        let far =
            item.duration.is_some_and(|time| song.seconds > 0 && time.as_secs().abs_diff(song.seconds) > SAME_LENGTH);
        if title.is_empty() || far || !by.iter().any(|name| singers.contains(name)) {
            return None;
        }
        let other = key(&plain_title(&item.title));
        if other == title {
            return Some(0);
        }
        let longer = !other.is_empty() && (other.starts_with(&title) || title.starts_with(&other));
        if longer && same_version(&song.title, &item.title) {
            return Some(1);
        }
        // Then the length must say it, to the second, and the service must like it too.
        let exact = item.duration.is_some_and(|time| song.seconds > 0 && time.as_secs().abs_diff(song.seconds) <= 1);
        let unlike = other_script(&plain_title(&song.title), &plain_title(&item.title));
        (at < 3 && exact && unlike && same_version(&song.title, &item.title)).then_some(2)
    };
    // `min_by_key` takes the first of equals, which is the one the service likes most.
    let ranked = found.into_iter().enumerate().filter_map(|(at, item)| Some((rank(at, &item)?, item)));
    ranked.min_by_key(|(rank, _)| *rank).map(|(_, item)| item)
}

// ---- Files -------------------------------------------------------------------------------------

fn read_folder(folder: &Path) -> Vec<(String, Vec<Wanted>)> {
    let mut files: Vec<PathBuf> =
        fs::read_dir(folder).into_iter().flatten().filter_map(Result::ok).map(|entry| entry.path()).collect();
    files.sort();
    let mut lists = Vec::new();
    for path in files {
        let kind = path.extension().and_then(|kind| kind.to_str()).unwrap_or_default().to_lowercase();
        let small = fs::metadata(&path).is_ok_and(|about| about.is_file() && about.len() <= LARGEST);
        if !small || !matches!(kind.as_str(), "json" | "csv") {
            continue;
        }
        let Ok(bytes) = fs::read(&path) else { continue };
        let name = path.file_stem().and_then(|name| name.to_str()).unwrap_or("Playlist").replace('_', " ");
        if kind == "csv" {
            lists.push((name, table(&String::from_utf8_lossy(&bytes))));
        } else if let Ok(value) = serde_json::from_slice(&bytes) {
            lists.extend(document(&value));
        }
    }
    lists.retain_mut(|(title, songs)| {
        *title = clean(title).unwrap_or_else(|| "Playlist".into());
        songs.truncate(MOST_SONGS);
        !songs.is_empty()
    });
    lists
}

fn wanted(title: &str, artist: &str, album: &str, seconds: u64) -> Option<Wanted> {
    let text = |text: &str| clean(text).unwrap_or_default();
    Some(Wanted { title: clean(title)?, artist: clean(artist)?, album: text(album), seconds })
}

/// `Playlist1.json` and `YourLibrary.json` from Spotify.
fn document(value: &Value) -> Vec<(String, Vec<Wanted>)> {
    let text = |value: &Value, name: &str| value[name].as_str().unwrap_or_default().to_owned();
    let mut lists: Vec<(String, Vec<Wanted>)> = Vec::new();
    for list in value["playlists"].as_array().into_iter().flatten() {
        // Podcasts and files of the user's own have no track here.
        let song = |item: &Value| {
            let track = &item["track"];
            wanted(&text(track, "trackName"), &text(track, "artistName"), &text(track, "albumName"), 0)
        };
        let songs = list["items"].as_array().into_iter().flatten().filter_map(song).collect();
        lists.push((text(list, "name"), songs));
    }
    if let Some(tracks) = value["tracks"].as_array() {
        let song = |track: &Value| wanted(&text(track, "track"), &text(track, "artist"), &text(track, "album"), 0);
        lists.push(("Liked songs from Spotify".into(), tracks.iter().filter_map(song).collect()));
    }
    lists
}

/// A table with a line of names at its top, as tools like Exportify write it.
fn table(text: &str) -> Vec<Wanted> {
    let mut rows = cells(text.trim_start_matches('\u{FEFF}')).into_iter();
    let head: Vec<String> = rows.next().unwrap_or_default().iter().map(|name| key(name)).collect();
    let column = |names: &[&str]| names.iter().find_map(|name| head.iter().position(|known| known == name));
    let (Some(title), Some(artist)) = (
        column(&["trackname", "title", "track", "song", "name"]),
        column(&["artistnames", "artistname", "artists", "artist"]),
    ) else {
        return Vec::new();
    };
    let album = column(&["albumname", "album"]);
    let length = column(&["durationms", "trackdurationms"]);
    let cell = |row: &[String], at: Option<usize>| at.and_then(|at| row.get(at)).cloned().unwrap_or_default();
    rows.filter_map(|row| {
        let seconds = cell(&row, length).parse::<u64>().map_or(0, |ms| ms / 1000);
        wanted(&cell(&row, Some(title)), &cell(&row, Some(artist)), &cell(&row, album), seconds)
    })
    .collect()
}

/// Cells of a table with commas, in which quoted ones may contain commas, lines and `""`.
fn cells(text: &str) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut cell) = (Vec::new(), Vec::new(), String::new());
    let (mut quoted, mut signs) = (false, text.chars().peekable());
    while let Some(sign) = signs.next() {
        match sign {
            '"' if quoted && signs.peek() == Some(&'"') => {
                cell.push('"');
                signs.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => row.push(std::mem::take(&mut cell)),
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            '\r' if !quoted => {}
            other => cell.push(other),
        }
    }
    row.push(cell);
    rows.push(row);
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use melofy_provider_api::{ItemId, ItemKind};

    fn item(title: &str, artist: &str, seconds: u64) -> Item {
        Item {
            id: ItemId::new(format!("song:{}", key(title))),
            kind: ItemKind::Track,
            title: title.into(),
            artist: Some(artist.into()),
            album: None,
            track_number: None,
            duration: Some(Duration::from_secs(seconds)),
            artwork: None,
            explicit: false,
        }
    }

    #[test]
    fn the_same_song_or_none() {
        let song = |title: &str, seconds| Wanted {
            title: title.into(),
            artist: "Ann Bell".into(),
            album: String::new(),
            seconds,
        };
        let all = || {
            vec![
                item("Low Tide", "A Choir", 200),
                item("Low Tide (Live)", "Ann Bell", 200),
                item("Low Tide, Pt. 2", "Ann Bell", 200),
                item("Low Tide (feat. Bo)", "Ann Bell & Bo", 203),
            ]
        };
        let of = |song: &Wanted| best(song, all()).map(|item| item.title);
        assert_eq!(of(&song("Low Tide - 2011 Remaster", 201)).as_deref(), Some("Low Tide (feat. Bo)"));
        assert_eq!(of(&song("Low Tide - Live", 0)).as_deref(), Some("Low Tide (Live)"));
        assert_eq!(of(&song("Low Tide", 300)), None);
        assert_eq!(of(&song("High Tide", 0)), None);
        assert_eq!(best(&song("Low Tide", 0), vec![item("Low Tide (Karaoke)", "Ann Bell", 200)]), None);
        // The same title in another script, which only the length can tell.
        let foreign =
            |title: &str, artist: &str, seconds| best(&song("Low Tide", 200), vec![item(title, artist, seconds)]);
        assert!(foreign("引き潮", "Ann Bell", 201).is_some());
        assert_eq!(foreign("引き潮", "Ann Bell", 203), None);
        assert_eq!(foreign("引き潮", "A Choir", 200), None);
        assert_eq!(foreign("引き潮 (Live)", "Ann Bell", 200), None);
        assert_eq!(foreign("High Water", "Ann Bell", 200), None);
    }

    #[test]
    fn a_folder_comes_over_and_goes_on_after_a_stop() {
        let folder = std::env::temp_dir().join(format!("melofy-saved-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let track = |title: &str| json!({ "track": { "trackName": title, "artistName": "Ann", "albumName": "A" } });
        let lists = json!({ "playlists": [
            { "name": "Night\n drive", "items": [track("One"), { "episode": {} , "track": null }, track("Two")] },
            { "name": "Empty", "items": [] }] });
        fs::write(folder.join("Playlist1.json"), lists.to_string()).unwrap();
        fs::write(folder.join("Identity.json"), "{\"displayName\":\"x\"}").unwrap();
        fs::write(folder.join("My_table.csv"), "\u{FEFF}\"Track Name\",\"Artist Name(s)\",\"Duration (ms)\"\r\n\"Three, \"\"part\"\"\",\"Ann,Bo\",200000\r\n").unwrap();
        let file = folder.join("lists");
        let saved = Saved::new(Some(file.clone()));
        assert!(!saved.take(&folder.join("nothing")) && saved.state().problem == Some(Problem::NotFound));
        assert!(saved.take(&folder) && saved.take(&folder));
        let titles =
            |saved: &Saved| saved.overview().into_iter().map(|(_, title, count)| (title, count)).collect::<Vec<_>>();
        assert_eq!(titles(&saved), [("My table".into(), 0), ("Night drive".into(), 0)], "twice is once");

        let find = |text: &str| match text {
            _ if text.starts_with("Three") => Ok(vec![item("Three, \"part\"", "Ann, Bo", 201)]),
            _ if text.starts_with("One") => Ok(vec![item("Another", "Ann", 200)]),
            _ => Err(ProviderError::Offline),
        };
        let named = |item: Item| Some(format!("{}\tx", item.id.as_str()));
        saved.search(find, named, || {});
        let state = saved.state();
        assert_eq!((state.total, state.left, state.running, state.problem), (3, 1, false, Some(Problem::Offline)));
        assert_eq!(state.missing, [("One".into(), "Ann".into())]);
        let saved = Saved::new(Some(file));
        saved.search(|_| Ok(vec![item("Two", "Ann", 200)]), named, || {});
        assert_eq!((saved.state().left, saved.songs(1)), (0, vec!["song:two\tx".into()]));
        saved.drop_missing();
        saved.forget(0);
        assert_eq!((saved.state().total, titles(&saved)), (1, vec![("Night drive".into(), 1)]));
        saved.undo();
        assert_eq!(titles(&saved).len(), 2);
        fs::remove_dir_all(folder).unwrap();
    }
}
