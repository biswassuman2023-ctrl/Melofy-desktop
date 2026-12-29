//! The files that an installer carries behind its own program code. `tools/release.js` writes them:
//!
//! ```text
//! program | deflate( length of the list, 4 bytes | list as JSON | files ) | length, 8 bytes | mark
//! ```

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use serde_json::Value;

const MARK: &[u8; 8] = b"MELOFYP1";
const MOST: u64 = 400 * 1024 * 1024;

pub struct Pack {
    pub version: String,
    pub files: Vec<(String, Vec<u8>)>,
}

/// `Ok(None)` for a program that carries nothing, such as the one that removes Melofy.
pub fn read(program: &Path) -> Result<Option<Pack>, String> {
    let broken = |_| "The installer is damaged. Load it again.".to_owned();
    let mut file = File::open(program).map_err(broken)?;
    let size = file.metadata().map_err(broken)?.len();
    let mut tail = [0; 16];
    if size < 16 {
        return Ok(None);
    }
    file.seek(SeekFrom::Start(size - 16)).map_err(broken)?;
    file.read_exact(&mut tail).map_err(broken)?;
    if &tail[8..] != MARK {
        return Ok(None);
    }
    let length = u64::from_le_bytes(tail[..8].try_into().unwrap_or_default());
    let start = (size - 16).checked_sub(length).ok_or("The installer is damaged. Load it again.")?;
    file.seek(SeekFrom::Start(start)).map_err(broken)?;
    let mut all = Vec::new();
    flate2::read::ZlibDecoder::new(file.take(length)).take(MOST).read_to_end(&mut all).map_err(broken)?;
    unpack(&all).map(Some).ok_or_else(|| "The installer is damaged. Load it again.".into())
}

fn unpack(all: &[u8]) -> Option<Pack> {
    let (length, rest) = all.split_first_chunk::<4>()?;
    let (list, mut rest) = rest.split_at_checked(u32::from_le_bytes(*length) as usize)?;
    let list: Value = serde_json::from_slice(list).ok()?;
    let mut files = Vec::new();
    for file in list["files"].as_array()? {
        let name = file["name"].as_str()?;
        // Only a plain name can never lead out of the folder.
        let plain = |sign: u8| sign.is_ascii_alphanumeric() || b"-.".contains(&sign);
        if name.is_empty() || name.starts_with('.') || !name.bytes().all(plain) {
            return None;
        }
        let bytes;
        (bytes, rest) = rest.split_at_checked(file["size"].as_u64()? as usize)?;
        files.push((name.into(), bytes.into()));
    }
    let version = list["version"].as_str()?.into();
    (rest.is_empty() && !files.is_empty()).then_some(Pack { version, files })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packed(name: &str, size: usize, bytes: &[u8]) -> Vec<u8> {
        let list = serde_json::json!({ "version": "1.2.3", "files": [{ "name": name, "size": size }] }).to_string();
        [&(list.len() as u32).to_le_bytes(), list.as_bytes(), bytes].concat()
    }

    #[test]
    fn only_whole_packs_with_plain_names() {
        let good = unpack(&packed("melofy.exe", 3, b"abc")).unwrap();
        assert_eq!((good.version.as_str(), &good.files[0].1[..]), ("1.2.3", &b"abc"[..]));
        assert!(unpack(&packed("melofy.exe", 4, b"abc")).is_none());
        assert!(unpack(&packed("melofy.exe", 2, b"abc")).is_none());
        for name in ["", "..", "../a", "a\\b", "a/b", "C:a", ".hidden"] {
            assert!(unpack(&packed(name, 3, b"abc")).is_none(), "{name}");
        }
        assert!(unpack(b"").is_none() && unpack(&[255; 9]).is_none());
    }
}
