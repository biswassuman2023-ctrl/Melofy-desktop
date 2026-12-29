//! Files in the folder of Melofy: put there together or not at all, and only these taken away.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub const PROGRAM: &str = "melofy.exe";
pub const REMOVER: &str = "uninstall.exe";
/// Everything that any installer has put into the folder.
pub const FILES: [&str; 3] = [PROGRAM, "licences.txt", REMOVER];

fn with(folder: &Path, name: &str, end: &str) -> PathBuf {
    folder.join(format!("{name}.{end}"))
}

/// Writes all files beside the present ones first, then exchanges them. If one cannot be exchanged,
/// everything is as before.
pub fn put(folder: &Path, files: &[(String, Vec<u8>)]) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let done = write(folder, files).and_then(|()| exchange(folder, files));
    for (name, _) in files {
        // An old program that still runs cannot be deleted. The next installation does it.
        let _ = fs::remove_file(with(folder, name, "new"));
        let _ = fs::remove_file(with(folder, name, "old"));
    }
    done
}

fn write(folder: &Path, files: &[(String, Vec<u8>)]) -> io::Result<()> {
    for (name, bytes) in files {
        let mut file = fs::File::create(with(folder, name, "new"))?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    Ok(())
}

fn exchange(folder: &Path, files: &[(String, Vec<u8>)]) -> io::Result<()> {
    let mut done: Vec<(&str, bool)> = Vec::new();
    for (name, _) in files {
        let (now, old) = (folder.join(name), with(folder, name, "old"));
        let _ = fs::remove_file(&old);
        let there = now.exists();
        let result = if there { fs::rename(&now, &old) } else { Ok(()) };
        let result = result.and_then(|()| {
            fs::rename(with(folder, name, "new"), &now).inspect_err(|_| {
                if there {
                    let _ = fs::rename(&old, &now);
                }
            })
        });
        if let Err(error) = result {
            for (name, there) in done.into_iter().rev() {
                let now = folder.join(name);
                let _ = fs::remove_file(&now);
                if there {
                    let _ = fs::rename(with(folder, name, "old"), &now);
                }
            }
            return Err(error);
        }
        done.push((name, there));
    }
    Ok(())
}

/// Removes the files of Melofy and its folder, unless somebody has put something else there.
pub fn take(folder: &Path) -> io::Result<()> {
    for name in FILES {
        match fs::remove_file(folder.join(name)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        // An old one can be the program that is removing everything right now.
        let _ = fs::remove_file(with(folder, name, "old"));
        let _ = fs::remove_file(with(folder, name, "new"));
    }
    // Fails if it is not empty, and then it should stay.
    let _ = fs::remove_dir(folder);
    Ok(())
}

/// The library, settings and playlists of Melofy. Any other folder is left alone.
pub fn forget(data: &Path) -> io::Result<()> {
    if !data.join("melofy.db").is_file() { Ok(()) } else { fs::remove_dir_all(data) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("melofy-place-{name}-{}", std::process::id()))
    }

    fn files(text: &str) -> Vec<(String, Vec<u8>)> {
        FILES.iter().map(|name| (name.to_string(), format!("{name} {text}").into_bytes())).collect()
    }

    #[test]
    fn files_come_are_renewed_and_go() {
        let folder = folder("all");
        put(&folder, &files("1")).unwrap();
        put(&folder, &files("2")).unwrap();
        assert_eq!(fs::read_to_string(folder.join(PROGRAM)).unwrap(), "melofy.exe 2");
        assert_eq!(fs::read_dir(&folder).unwrap().count(), FILES.len(), "nothing is left over");
        // Something of the user in the folder stays.
        fs::write(folder.join("mine.txt"), "x").unwrap();
        take(&folder).unwrap();
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        fs::remove_file(folder.join("mine.txt")).unwrap();
        take(&folder).unwrap();
        assert!(!folder.exists());
        take(&folder).unwrap();
    }

    #[test]
    fn a_failure_leaves_everything_as_it_was() {
        let folder = folder("fail");
        put(&folder, &files("1")).unwrap();
        // The last file cannot be exchanged while somebody holds it like this.
        let held = {
            use std::os::windows::fs::OpenOptionsExt;
            fs::OpenOptions::new().read(true).share_mode(1).open(folder.join(REMOVER)).unwrap()
        };
        assert!(put(&folder, &files("2")).is_err());
        drop(held);
        for name in FILES {
            assert_eq!(fs::read_to_string(folder.join(name)).unwrap(), format!("{name} 1"));
        }
        assert_eq!(fs::read_dir(&folder).unwrap().count(), FILES.len());
        take(&folder).unwrap();
    }

    #[test]
    fn only_a_folder_with_a_library_is_forgotten() {
        let folder = folder("data");
        fs::create_dir_all(folder.join("covers")).unwrap();
        forget(&folder).unwrap();
        assert!(folder.exists());
        fs::write(folder.join("melofy.db"), "").unwrap();
        forget(&folder).unwrap();
        assert!(!folder.exists());
        forget(&folder).unwrap();
    }
}
