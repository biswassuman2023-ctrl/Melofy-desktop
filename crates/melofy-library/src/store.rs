//! The database file. Only the library's own thread writes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use melofy_api::Rgb;
use rusqlite::{Connection, Row, Transaction, params};

use crate::Error;

/// Raised with every new entry of `MIGRATIONS`.
const MIGRATIONS: [&str; 1] = [
    // Identifiers are kept when a file is read again, so that queues and playlists stay valid.
    // `uid` names a song across devices; two installations never invent the same one.
    "CREATE TABLE folder (
        id INTEGER PRIMARY KEY,
        path TEXT NOT NULL UNIQUE
    );
    CREATE TABLE song (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        uid BLOB NOT NULL UNIQUE DEFAULT (randomblob(16)),
        folder INTEGER NOT NULL REFERENCES folder(id) ON DELETE CASCADE,
        path TEXT NOT NULL,
        size INTEGER NOT NULL,
        modified INTEGER NOT NULL,
        added INTEGER NOT NULL,
        missing_since INTEGER,
        title TEXT NOT NULL,
        artist TEXT,
        album TEXT,
        album_artist TEXT,
        year INTEGER NOT NULL,
        disc INTEGER NOT NULL,
        track INTEGER NOT NULL,
        length_ms INTEGER NOT NULL,
        UNIQUE (folder, path)
    );
    CREATE TABLE album (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        key TEXT NOT NULL UNIQUE,
        look_of INTEGER,
        spine INTEGER NOT NULL DEFAULT 0,
        ink INTEGER NOT NULL DEFAULT 0
    );
    CREATE TABLE artist (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        key TEXT NOT NULL UNIQUE
    );
    CREATE TABLE setting (
        name TEXT PRIMARY KEY,
        value TEXT NOT NULL
    ) WITHOUT ROWID;",
];

pub struct Store {
    db: Connection,
}

#[derive(Clone, Debug)]
pub struct FolderRow {
    pub id: i64,
    pub path: PathBuf,
}

/// What is written about one file.
#[derive(Clone, Debug, Default)]
pub struct SongData {
    /// Relative to the folder, with `/`.
    pub path: String,
    pub size: u64,
    /// Seconds since 1970.
    pub modified: i64,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub year: u16,
    pub disc: u16,
    pub track: u16,
    pub length: Duration,
}

pub struct SongRow {
    pub id: u32,
    pub folder: i64,
    pub added: i64,
    pub data: SongData,
}

/// What is needed to see whether a file has changed.
pub struct Known {
    pub id: u32,
    pub path: String,
    pub size: u64,
    pub modified: i64,
    pub missing: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct AlbumKey {
    pub id: u32,
    /// Newest change among the files the colours were made from. `None`: not made yet.
    pub look_of: Option<i64>,
    pub spine: Rgb,
    pub ink: Rgb,
}

impl Store {
    pub fn open(file: &Path) -> Result<Self, Error> {
        Self::prepare(Connection::open(file)?)
    }

    fn prepare(mut db: Connection) -> Result<Self, Error> {
        db.busy_timeout(Duration::from_secs(5))?;
        // Reading goes on while a scan writes. After a power cut the newest batch may be lost,
        // which the next scan repairs; the file stays whole.
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        db.pragma_update(None, "foreign_keys", "ON")?;
        let version: i64 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
        let have = usize::try_from(version).map_err(|_| Error::Newer)?;
        if have > MIGRATIONS.len() {
            return Err(Error::Newer);
        }
        for (step, sql) in MIGRATIONS.iter().enumerate().skip(have) {
            let change = db.transaction()?;
            change.execute_batch(sql)?;
            change.pragma_update(None, "user_version", step as i64 + 1)?;
            change.commit()?;
        }
        Ok(Self { db })
    }

    pub fn folders(&self) -> rusqlite::Result<Vec<FolderRow>> {
        let mut query = self.db.prepare("SELECT id, path FROM folder ORDER BY id")?;
        let rows = query
            .query_map([], |row| Ok(FolderRow { id: row.get(0)?, path: PathBuf::from(row.get::<_, String>(1)?) }))?;
        rows.collect()
    }

    pub fn add_folder(&self, path: &str) -> rusqlite::Result<()> {
        self.db.execute("INSERT OR IGNORE INTO folder (path) VALUES (?1)", [path]).map(drop)
    }

    /// Its songs go with it.
    pub fn forget_folder(&self, id: i64) -> rusqlite::Result<()> {
        self.db.execute("DELETE FROM folder WHERE id = ?1", [id]).map(drop)
    }

    pub fn known(&self, folder: i64) -> rusqlite::Result<Vec<Known>> {
        let mut query = self
            .db
            .prepare("SELECT id, path, size, modified, missing_since IS NOT NULL FROM song WHERE folder = ?1")?;
        let rows = query.query_map([folder], |row| {
            Ok(Known {
                id: row.get(0)?,
                path: row.get(1)?,
                size: row.get::<_, i64>(2)? as u64,
                modified: row.get(3)?,
                missing: row.get(4)?,
            })
        })?;
        rows.collect()
    }

    /// Everything that is there now, in the order in which it was found.
    pub fn songs(&self) -> rusqlite::Result<Vec<SongRow>> {
        let mut query = self.db.prepare(
            "SELECT id, folder, added, path, size, modified, title, artist, album, album_artist,
                    year, disc, track, length_ms
             FROM song WHERE missing_since IS NULL ORDER BY id",
        )?;
        let rows = query.query_map([], song)?;
        rows.collect()
    }

    /// All or nothing.
    pub fn change<T>(&mut self, run: impl FnOnce(&Change) -> rusqlite::Result<T>) -> rusqlite::Result<T> {
        let change = Change(self.db.transaction()?);
        let done = run(&change)?;
        change.0.commit()?;
        Ok(done)
    }

    pub fn album_keys(&self) -> rusqlite::Result<Vec<(String, AlbumKey)>> {
        let mut query = self.db.prepare("SELECT key, id, look_of, spine, ink FROM album")?;
        let rows = query.query_map([], |row| {
            let (spine, ink): (u32, u32) = (row.get(3)?, row.get(4)?);
            Ok((row.get(0)?, AlbumKey { id: row.get(1)?, look_of: row.get(2)?, spine: rgb(spine), ink: rgb(ink) }))
        })?;
        rows.collect()
    }

    pub fn artist_keys(&self) -> rusqlite::Result<Vec<(String, u32)>> {
        let mut query = self.db.prepare("SELECT key, id FROM artist")?;
        let rows = query.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect()
    }

    pub fn settings(&self) -> rusqlite::Result<HashMap<String, String>> {
        let mut query = self.db.prepare("SELECT name, value FROM setting")?;
        let rows = query.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect()
    }

    pub fn set_setting(&self, name: &str, value: &str) -> rusqlite::Result<()> {
        self.db.execute("INSERT OR REPLACE INTO setting (name, value) VALUES (?1, ?2)", [name, value]).map(drop)
    }
}

pub struct Change<'a>(Transaction<'a>);

impl Change<'_> {
    /// A new file, or a new state of a known one, which keeps its identifier.
    pub fn write(&self, folder: i64, song: &SongData, now: i64) -> rusqlite::Result<()> {
        // A file copied from an old disk is new here, but its own date sorts a first import far
        // better than one and the same second for everything.
        let added = song.modified.clamp(0, now);
        self.0
            .prepare_cached(
                "INSERT INTO song (folder, path, size, modified, added, title, artist, album, album_artist,
                                   year, disc, track, length_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                 ON CONFLICT (folder, path) DO UPDATE SET
                    size = ?3, modified = ?4, missing_since = NULL, title = ?6, artist = ?7, album = ?8,
                    album_artist = ?9, year = ?10, disc = ?11, track = ?12, length_ms = ?13",
            )?
            .execute(params![
                folder,
                song.path,
                song.size as i64,
                song.modified,
                added,
                song.title,
                song.artist,
                song.album,
                song.album_artist,
                song.year,
                song.disc,
                song.track,
                song.length.as_millis() as i64
            ])
            .map(drop)
    }

    pub fn missing(&self, id: u32, now: i64) -> rusqlite::Result<()> {
        self.0.prepare_cached("UPDATE song SET missing_since = ?2 WHERE id = ?1")?.execute((id, now)).map(drop)
    }

    pub fn back(&self, id: u32) -> rusqlite::Result<()> {
        self.0.prepare_cached("UPDATE song SET missing_since = NULL WHERE id = ?1")?.execute([id]).map(drop)
    }

    pub fn forget_missing(&self, before: i64) -> rusqlite::Result<()> {
        self.0.execute("DELETE FROM song WHERE missing_since < ?1", [before]).map(drop)
    }

    pub fn new_album(&self, key: &str) -> rusqlite::Result<u32> {
        self.0.prepare_cached("INSERT INTO album (key) VALUES (?1) RETURNING id")?.query_row([key], |row| row.get(0))
    }

    pub fn new_artist(&self, key: &str) -> rusqlite::Result<u32> {
        self.0.prepare_cached("INSERT INTO artist (key) VALUES (?1) RETURNING id")?.query_row([key], |row| row.get(0))
    }

    pub fn look(&self, album: u32, of: i64, spine: Rgb, ink: Rgb) -> rusqlite::Result<()> {
        self.0
            .prepare_cached("UPDATE album SET look_of = ?2, spine = ?3, ink = ?4 WHERE id = ?1")?
            .execute((album, of, number(spine), number(ink)))
            .map(drop)
    }
}

fn song(row: &Row) -> rusqlite::Result<SongRow> {
    Ok(SongRow {
        id: row.get(0)?,
        folder: row.get(1)?,
        added: row.get(2)?,
        data: SongData {
            path: row.get(3)?,
            size: row.get::<_, i64>(4)? as u64,
            modified: row.get(5)?,
            title: row.get(6)?,
            artist: row.get(7)?,
            album: row.get(8)?,
            album_artist: row.get(9)?,
            year: row.get(10)?,
            disc: row.get(11)?,
            track: row.get(12)?,
            length: Duration::from_millis(row.get::<_, i64>(13)?.max(0) as u64),
        },
    })
}

fn number(c: Rgb) -> u32 {
    u32::from_be_bytes([0, c.0, c.1, c.2])
}

fn rgb(number: u32) -> Rgb {
    let [_, r, g, b] = number.to_be_bytes();
    Rgb(r, g, b)
}
