//! What was heard on this computer, in a small text file that only grows. It is read when somebody
//! wants to see it and does not stay in memory.

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

/// Shown at most, each song once.
const SHOWN: usize = 500;
/// The file is made shorter when it has more bytes than this: about ten thousand songs.
const LARGE: u64 = 2 * 1024 * 1024;
/// Lines that stay then.
const STAY: usize = 5_000;

pub struct History {
    pub on: AtomicBool,
    /// Without a file nothing is kept.
    file: Option<PathBuf>,
    /// One at a time, and the last song, so that a pause does not count as hearing it again.
    last: Mutex<Option<String>>,
}

impl History {
    pub fn new(file: Option<PathBuf>) -> Self {
        Self { on: AtomicBool::new(false), file, last: Mutex::default() }
    }

    /// True if the history has changed.
    pub fn heard(&self, name: &str) -> bool {
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        if !self.on.load(Ordering::Acquire) || last.as_deref() == Some(name) || name.contains('\n') {
            return false;
        }
        *last = Some(name.into());
        self.add(name).is_ok()
    }

    fn add(&self, name: &str) -> io::Result<()> {
        let Some(path) = &self.file else { return Err(io::ErrorKind::NotFound.into()) };
        if fs::metadata(path).is_ok_and(|about| about.len() > LARGE) {
            let lines = self.lines();
            let new = path.with_extension("new");
            fs::write(&new, lines[lines.len().saturating_sub(STAY)..].join("\n") + "\n")?;
            fs::rename(new, path)?;
        }
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs());
        // In one step, so that a line is never half there.
        OpenOptions::new().create(true).append(true).open(path)?.write_all(format!("{now}\t{name}\n").as_bytes())
    }

    fn lines(&self) -> Vec<String> {
        let file = self.file.as_ref().and_then(|path| File::open(path).ok());
        file.map_or_else(Vec::new, |file| {
            BufReader::new(file.take(2 * LARGE))
                .split(b'\n')
                .map_while(Result::ok)
                .filter_map(|l| String::from_utf8(l).ok())
                .collect()
        })
    }

    /// Lasting names, the newest first.
    pub fn names(&self) -> Vec<String> {
        let mut seen = HashSet::new();
        let lines = self.lines();
        let names = lines.iter().rev().filter_map(|line| line.split_once('\t')).map(|(_, name)| name);
        names.filter(|name| seen.insert(*name)).take(SHOWN).map(Into::into).collect()
    }

    /// The file stays under another name until the next time, for [`Self::undo`].
    pub fn clear(&self) {
        if let Some(path) = &self.file {
            let _ = fs::rename(path, path.with_extension("old"));
        }
        *self.last.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// Songs heard since then stay as well.
    pub fn undo(&self) {
        let Some(path) = &self.file else { return };
        let since = self.lines();
        if fs::rename(path.with_extension("old"), path).is_ok() && !since.is_empty() {
            let all = [self.lines(), since].concat().join("\n") + "\n";
            let _ = fs::write(path, all);
        }
    }

    /// What was cleared is gone for good. For the end of the program.
    pub fn finish(&self) {
        if let Some(path) = &self.file {
            let _ = fs::remove_file(path.with_extension("old"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_song_once_and_back_after_clearing() {
        let folder = std::env::temp_dir().join(format!("melofy-history-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("history.tsv");
        let history = History::new(Some(path.clone()));
        assert!(!history.heard("a"), "off until it is said");
        history.on.store(true, Ordering::Release);
        assert_eq!(["a", "a", "b\tx", "a"].map(|name| history.heard(name)), [true, false, true, true]);
        assert_eq!(history.names(), ["a", "b\tx"]);
        assert_eq!(History::new(Some(path)).names(), ["a", "b\tx"], "it is still there after a restart");
        history.clear();
        assert!(history.names().is_empty());
        history.heard("c");
        history.undo();
        assert_eq!(history.names(), ["c", "a", "b\tx"]);
        history.clear();
        history.finish();
        history.undo();
        assert!(history.names().is_empty());
        fs::remove_dir_all(folder).unwrap();
    }
}
