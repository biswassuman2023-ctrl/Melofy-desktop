//! Item IDs of local files: paths relative to the chosen folder, with `/` between the parts.

use std::fs::{self, Metadata};
use std::io::{self, ErrorKind};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};

use melofy_provider_api::ProviderError;

/// Artist, album and disc need three levels. Sixteen allow generous sorting and still end loops.
pub const MAX_DEPTH: usize = 16;
/// Windows itself allows no more than 32767 characters.
const MAX_ID: usize = 32 * 1024;

/// Finds the file or folder of an ID. The ID may come from a damaged or manipulated playlist, so
/// it is never trusted: whatever does not lie in `root` is simply not found.
///
/// `root` must be canonical.
pub fn resolve(root: &Path, id: &str) -> Result<(PathBuf, Metadata), ProviderError> {
    if id.len() > MAX_ID {
        return Err(ProviderError::NotFound);
    }
    let mut path = root.to_path_buf();
    let mut found = None;
    for (depth, part) in id.split('/').enumerate() {
        if depth > MAX_DEPTH || !is_plain_name(part) {
            return Err(ProviderError::NotFound);
        }
        path.push(part);
        let metadata = fs::symlink_metadata(&path).map_err(|e| reason(&e))?;
        if is_link(&metadata) {
            return Err(ProviderError::NotFound);
        }
        found = Some(metadata);
    }
    // A second, independent check: ask Windows where this really is.
    let real = path.canonicalize().map_err(|e| reason(&e))?;
    if !real.starts_with(root) {
        return Err(ProviderError::NotFound);
    }
    Ok((real, found.ok_or(ProviderError::NotFound)?))
}

/// True for symbolic links and junctions, which can lead out of the folder or in circles. Files
/// of cloud services are reparse points too, but no links.
pub fn is_link(metadata: &Metadata) -> bool {
    metadata.file_type().is_symlink()
}

/// Kept in the cloud only. Reading such a file would download it without asking.
pub fn is_placeholder(metadata: &Metadata) -> bool {
    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_OPEN: u32 = 0x4_0000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
    metadata.file_attributes() & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0
}

/// One ordinary name, following "Naming Files, Paths, and Namespaces" in Microsoft's
/// documentation. This excludes `..`, drives, alternate streams, network paths and devices.
pub fn is_plain_name(name: &str) -> bool {
    let forbidden = |c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c);
    !name.is_empty()
        && !name.contains(forbidden)
        && !name.ends_with(['.', ' '])
        && !is_device(name)
}

/// `CON`, `nul.txt`, `COM1` and so on, which are devices in every folder.
fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end().to_uppercase();
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") {
        return true;
    }
    let number = stem.strip_prefix("COM").or_else(|| stem.strip_prefix("LPT"));
    let mut rest = number.unwrap_or_default().chars();
    matches!((rest.next(), rest.next()), (Some('0'..='9' | '¹' | '²' | '³'), None))
}

pub fn reason(error: &io::Error) -> ProviderError {
    match error.kind() {
        ErrorKind::NotFound | ErrorKind::NotADirectory | ErrorKind::InvalidFilename => {
            ProviderError::NotFound
        }
        ErrorKind::PermissionDenied => ProviderError::NotPermitted,
        // For example an unplugged disk or a network folder that is gone.
        _ => ProviderError::Offline,
    }
}
