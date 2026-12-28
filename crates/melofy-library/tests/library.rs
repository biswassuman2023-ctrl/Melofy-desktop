//! A real folder with small generated files, a real database, and what happens to both.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use lofty::config::WriteOptions;
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::tag::{Accessor, ItemKey, Tag, TagExt, TagType};
use melofy_api::{Library, LibraryCommand, SettingStorage, SongId, Sort, Timing};
use melofy_library::{Error, LocalLibrary};

/// Removed at the end, also if the test fails.
struct Place(PathBuf);

impl Place {
    fn new() -> Self {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let name = format!("melofy-library-{}-{}", std::process::id(), NUMBER.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        fs::create_dir_all(path.join("music")).unwrap();
        Self(path)
    }
    fn music(&self) -> PathBuf {
        self.0.join("music")
    }
    fn open(&self) -> LocalLibrary {
        LocalLibrary::open(&self.0.join("data")).unwrap()
    }
    /// Open, with the music folder in it and read.
    fn filled(&self) -> LocalLibrary {
        let library = self.open();
        library.manage(LibraryCommand::AddFolder(self.music()));
        wait(&library, |l| !l.status().unwrap().folders.is_empty());
        rest(&library);
        library
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn wait(library: &LocalLibrary, done: impl Fn(&LocalLibrary) -> bool) {
    let start = Instant::now();
    while !done(library) {
        assert!(start.elapsed() < Duration::from_secs(20), "the library did not get there");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Until nothing is read any more. A new command clears its place in the queue only when it is
/// taken, and the scan begins right after it, so a short rest in between is waited out.
fn rest(library: &LocalLibrary) {
    let mut quiet = 0;
    wait(library, |_| true);
    let start = Instant::now();
    while quiet < 20 {
        assert!(start.elapsed() < Duration::from_secs(20), "the scan does not end");
        std::thread::sleep(Duration::from_millis(5));
        quiet = if library.status().unwrap().scan.is_none() { quiet + 1 } else { 0 };
    }
}

fn rescan(library: &LocalLibrary) {
    library.manage(LibraryCommand::Rescan);
    rest(library);
}

/// Silence: 8-bit mono at 8 kHz.
fn wav(path: &Path, seconds: f32) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let count = (seconds * 8000.0) as u32;
    let mut bytes = Vec::new();
    bytes.extend(b"RIFF");
    bytes.extend((36 + count).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16_u32.to_le_bytes());
    bytes.extend([1, 0, 1, 0]);
    bytes.extend(8000_u32.to_le_bytes());
    bytes.extend(8000_u32.to_le_bytes());
    bytes.extend([1, 0, 8, 0]);
    bytes.extend(b"data");
    bytes.extend(count.to_le_bytes());
    bytes.resize(bytes.len() + count as usize, 128);
    fs::write(path, bytes).unwrap();
}

struct Song<'a> {
    title: &'a str,
    artist: &'a str,
    album: &'a str,
    owner: Option<&'a str>,
    disc: u32,
    track: u32,
}

const SONG: Song = Song { title: "Ferry", artist: "Harbour Static", album: "Low Tide", owner: None, disc: 1, track: 1 };

fn tagged(path: &Path, song: &Song, picture: Option<Vec<u8>>) {
    wav(path, 1.5);
    let mut tag = Tag::new(TagType::Id3v2);
    tag.set_title(song.title.into());
    tag.set_artist(song.artist.into());
    tag.set_album(song.album.into());
    tag.set_disk(song.disc);
    tag.set_track(song.track);
    tag.insert_text(ItemKey::RecordingDate, "2024-05-01".into());
    if let Some(owner) = song.owner {
        tag.insert_text(ItemKey::AlbumArtist, owner.into());
    }
    if let Some(bytes) = picture {
        tag.push_picture(Picture::unchecked(bytes).pic_type(PictureType::CoverFront).mime_type(MimeType::Png).build());
    }
    tag.save_to_path(path, WriteOptions::default()).unwrap();
}

/// A picture of one colour, wider than high.
fn png(red: u8, green: u8, blue: u8) -> Vec<u8> {
    let picture = image::RgbImage::from_pixel(90, 60, image::Rgb([red, green, blue]));
    let mut bytes = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    bytes.into_inner()
}

fn titles(library: &LocalLibrary, songs: &[SongId]) -> Vec<String> {
    songs.iter().map(|id| library.song(*id).unwrap().title.to_string()).collect()
}

fn album_names(library: &LocalLibrary) -> Vec<(String, String)> {
    let ids = library.albums("", Sort::Title);
    ids.iter().map(|id| library.album(*id).unwrap()).map(|a| (a.title.to_string(), a.artist.to_string())).collect()
}

#[test]
fn a_new_library_is_empty_and_a_folder_fills_it() {
    let place = Place::new();
    let music = place.music();
    tagged(&music.join("a/two.wav"), &Song { title: "Zwei", track: 2, ..SONG }, None);
    tagged(&music.join("a/one.wav"), &Song { title: "Eins", track: 1, ..SONG }, Some(png(200, 30, 40)));
    tagged(&music.join("a/disc 2/x.wav"), &Song { title: "Drei", disc: 2, ..SONG }, None);
    fs::write(music.join("a/readme.txt"), "no music").unwrap();

    let empty = place.open();
    assert!(empty.albums("", Sort::default()).is_empty() && empty.status().unwrap().folders.is_empty());
    drop(empty);
    let library = place.filled();

    let albums = library.albums("", Sort::default());
    assert_eq!(albums.len(), 1);
    let album = library.album(albums[0]).unwrap();
    assert_eq!((&*album.title, &*album.artist, album.year, album.songs), ("Low Tide", "Harbour Static", 2024, 3));
    let songs = library.album_songs(album.id);
    assert_eq!(titles(&library, &songs), ["Eins", "Zwei", "Drei"]);
    let song = library.song(songs[0]).unwrap();
    assert_eq!(song.length, Duration::from_millis(1500));
    assert!(library.file(song.id).unwrap().is_file());

    // The spine took its colour from the picture, and the cover is a square of it.
    assert!(album.spine.0 > album.spine.1 * 2, "{:?}", album.spine);
    let cover = library.cover(album.id, 500).unwrap();
    assert_eq!((cover.side, cover.rgba.len()), (60, 60 * 60 * 4));
    assert_eq!(cover.rgba[..4], [200, 30, 40, 255]);
    assert_eq!(library.cover(album.id, 32).unwrap().side, 32);
    assert_eq!(&*library.artist(album.artist_id).unwrap().name, "Harbour Static");
    assert_eq!(library.artist_albums(album.artist_id)[..], [album.id]);
}

#[test]
fn identifiers_survive_a_restart_changed_tags_and_a_missing_file() {
    let place = Place::new();
    let (one, two) = (place.music().join("1.wav"), place.music().join("2.wav"));
    tagged(&one, &SONG, None);
    tagged(&two, &Song { title: "Other", track: 2, ..SONG }, None);
    let library = place.filled();
    let before = library.songs("", Sort::default());
    let album = library.albums("", Sort::default())[0];
    drop(library);

    let library = place.open();
    assert_eq!(library.songs("", Sort::default()), before, "known before anything is read");
    rest(&library);
    assert_eq!(library.songs("", Sort::default()), before);
    assert_eq!(library.albums("", Sort::default())[0], album);

    tagged(&one, &Song { title: "Ferry in Fog, remastered", ..SONG }, None);
    rescan(&library);
    assert_eq!(titles(&library, &before), ["Ferry in Fog, remastered", "Other"]);

    let away = place.0.join("away.wav");
    fs::rename(&two, &away).unwrap();
    rescan(&library);
    assert_eq!(library.songs("", Sort::default())[..], before[..1]);
    fs::rename(&away, &two).unwrap();
    rescan(&library);
    assert_eq!(library.songs("", Sort::default()), before);
}

#[test]
fn a_disk_that_is_gone_does_not_empty_the_library() {
    let place = Place::new();
    tagged(&place.music().join("1.wav"), &SONG, None);
    let library = place.filled();
    fs::rename(place.music(), place.0.join("unplugged")).unwrap();
    rescan(&library);
    assert_eq!(library.songs("", Sort::default()).len(), 1);
    assert!(!library.status().unwrap().folders[0].available);
    fs::rename(place.0.join("unplugged"), place.music()).unwrap();
    rescan(&library);
    assert!(library.status().unwrap().folders[0].available);
}

#[test]
fn forgetting_a_folder_leaves_the_files() {
    let place = Place::new();
    let file = place.music().join("1.wav");
    tagged(&file, &SONG, None);
    let library = place.filled();
    // A folder inside one that is known adds nothing, and one around it replaces it.
    fs::create_dir(place.music().join("inner")).unwrap();
    library.manage(LibraryCommand::AddFolder(place.music().join("inner")));
    library.manage(LibraryCommand::AddFolder(place.0.join("no such folder")));
    rest(&library);
    assert_eq!(library.status().unwrap().folders.len(), 1);
    library.manage(LibraryCommand::AddFolder(place.0.clone()));
    rest(&library);
    let folders = library.status().unwrap().folders;
    assert_eq!((folders.len(), library.songs("", Sort::default()).len()), (1, 1));
    library.manage(LibraryCommand::ForgetFolder(folders[0].path.clone()));
    rest(&library);
    assert!(library.songs("", Sort::default()).is_empty() && library.status().unwrap().folders.is_empty());
    assert!(file.is_file());
}

#[test]
fn albums_are_put_together_the_way_people_mean_them() {
    let place = Place::new();
    let music = place.music();
    // The same title by two artists, each with an album artist.
    for artist in ["Ines Marrow", "Oda Fell"] {
        let song = Song { artist, album: "Greatest Hits", owner: Some(artist), ..SONG };
        tagged(&music.join(format!("{artist}.wav")), &song, None);
    }
    // One collection without an album artist, in one folder.
    for (at, artist) in ["Calder", "Tomas Reyl"].iter().enumerate() {
        let song = Song { artist, album: "Harbour Night", track: at as u32 + 1, ..SONG };
        tagged(&music.join(format!("Mix/{at}.wav")), &song, None);
    }
    // No tags at all: the names speak.
    wav(&music.join("Tape/02 - Salt.wav"), 0.5);
    wav(&music.join("Tape/01 - Rain.wav"), 0.5);
    let library = place.filled();
    let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    let mut names = album_names(&library);
    names.sort();
    assert_eq!(
        names,
        [
            pair("Greatest Hits", "Ines Marrow"),
            pair("Greatest Hits", "Oda Fell"),
            pair("Harbour Night", "Various artists"),
            pair("Tape", "Unknown artist"),
        ]
    );
    let tape = library.albums("tape", Sort::default())[0];
    assert_eq!(titles(&library, &library.album_songs(tape)), ["Rain", "Salt"]);
}

#[test]
fn searching_folds_accents_and_wants_every_word() {
    let place = Place::new();
    let songs = [("Été à la mer", "Maré"), ("Mer", "Ines"), ("बारिश", "नदी मंडली")];
    for (at, (title, artist)) in songs.iter().enumerate() {
        tagged(&place.music().join(format!("{at}.wav")), &Song { title, artist, ..SONG }, None);
    }
    let library = place.filled();
    let find = |filter| titles(&library, &library.songs(filter, Sort::Title));
    assert_eq!(find("mer"), ["Été à la mer", "Mer"]);
    assert_eq!(find("mare ete"), ["Été à la mer"]);
    assert_eq!(find("नदी"), ["बारिश"]);
    assert!(find("mer nothing").is_empty());
}

#[test]
fn lyrics_from_beside_and_from_inside() {
    let place = Place::new();
    let (one, two) = (place.music().join("1.wav"), place.music().join("2.wav"));
    tagged(&one, &SONG, None);
    fs::write(one.with_extension("lrc"), "[00:01.00]<00:01.00>one <00:01.50>word<00:02.00>").unwrap();
    wav(&two, 1.0);
    let mut tag = Tag::new(TagType::Id3v2);
    tag.set_title("Second".into());
    tag.insert_text(ItemKey::UnsyncLyrics, "first line\nsecond line".into());
    tag.save_to_path(&two, WriteOptions::default()).unwrap();
    let library = place.filled();
    let of = |title| library.lyrics(library.songs(title, Sort::default())[0]);
    assert_eq!(of("ferry").unwrap().timing, Timing::Word);
    let plain = of("second").unwrap();
    assert_eq!((plain.timing, plain.lines.len()), (Timing::None, 2));
}

#[test]
fn damaged_and_hostile_files_do_no_harm() {
    let place = Place::new();
    let music = place.music();
    fs::write(music.join("empty.mp3"), "").unwrap();
    fs::write(music.join("noise.flac"), (0..5000_u32).map(|i| ((i * 7919) >> 3) as u8).collect::<Vec<_>>()).unwrap();
    fs::write(music.join("._ghost.mp3"), "from a Mac").unwrap();
    tagged(&music.join("bad picture.wav"), &SONG, Some(b"\x89PNG\r\n\x1a\nand nothing more".to_vec()));
    tagged(&music.join("long.wav"), &Song { title: &"\u{202E}x".repeat(5000), ..SONG }, None);
    let library = place.filled();
    assert_eq!(library.songs("", Sort::default()).len(), 4);
    assert_eq!(library.songs("empty", Sort::default()).len(), 1);
    for album in library.albums("", Sort::default()).iter() {
        assert!(library.cover(*album, 100).is_none());
    }
    for id in library.songs("", Sort::default()).iter() {
        let title = library.song(*id).unwrap().title;
        assert!(title.chars().count() <= 500 && !title.contains('\u{202E}'));
    }
}

#[test]
fn settings_are_kept_and_a_newer_database_is_not_touched() {
    let place = Place::new();
    let library = place.open();
    assert_eq!(library.load("volume"), None);
    library.save("volume", "1|0.35".into());
    drop(library);
    assert_eq!(place.open().load("volume").as_deref(), Some("1|0.35"));

    let file = place.0.join("data/melofy.db");
    rusqlite::Connection::open(&file).unwrap().pragma_update(None, "user_version", 99).unwrap();
    assert!(matches!(LocalLibrary::open(&place.0.join("data")), Err(Error::Newer)));
    fs::write(&file, "this is no database, but a text that is long enough to look at").unwrap();
    let _ = fs::remove_file(file.with_extension("db-wal"));
    assert!(matches!(LocalLibrary::open(&place.0.join("data")), Err(Error::Database(_))));
}
