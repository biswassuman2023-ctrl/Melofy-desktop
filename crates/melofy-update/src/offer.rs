//! What a release says about itself: a small signed text beside the installer.
//!
//! ```text
//! { "signed": "{\"version\":\"1.2.3\", …}", "signature": "base64" }
//! ```
//!
//! The signature covers the text exactly as it stands, so nothing has to be written the same way twice.

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Before the text when it is signed, so that no other signature of this key can be used here.
const PURPOSE: &[u8] = b"Melofy update 1\n";
/// An installer larger than this is a mistake.
pub const MOST_BYTES: u64 = 200 * 1024 * 1024;
const NOTES: usize = 160;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub version: Version,
    /// Name of the installer beside the text.
    pub file: String,
    pub size: u64,
    pub sha256: [u8; 32],
    pub notes: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version([u32; 3]);

impl Version {
    pub fn read(text: &str) -> Option<Self> {
        let mut parts = text.split('.').map(|part| {
            let plain = !part.is_empty() && part.len() < 7 && part.bytes().all(|sign| sign.is_ascii_digit());
            plain.then(|| part.parse().ok()).flatten()
        });
        let version = Self([parts.next()??, parts.next()??, parts.next()??]);
        parts.next().is_none().then_some(version)
    }

    /// Of the running program.
    pub fn own() -> Self {
        Self::read(env!("CARGO_PKG_VERSION")).unwrap_or(Self([0; 3]))
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0[0], self.0[1], self.0[2])
    }
}

/// Sixty-four or thirty-two bytes in the usual signs.
pub fn hex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let text = text.trim().as_bytes();
    let mut bytes = [0; N];
    if text.len() != N * 2 {
        return None;
    }
    for (byte, pair) in bytes.iter_mut().zip(text.chunks_exact(2)) {
        let digit = |sign: u8| (sign as char).to_digit(16);
        *byte = (digit(pair[0])? * 16 + digit(pair[1])?) as u8;
    }
    Some(bytes)
}

impl Offer {
    /// `None` unless the text carries a signature of `key` and makes sense.
    pub fn read(text: &[u8], key: &[u8; 64]) -> Option<Self> {
        let outer: Value = serde_json::from_slice(text).ok()?;
        let signed = outer["signed"].as_str()?;
        let signature = BASE64_STANDARD.decode(outer["signature"].as_str()?).ok()?;
        let hash = Sha256::new().chain_update(PURPOSE).chain_update(signed).finalize();
        if !melofy_platform::signature::verify(key, &hash.into(), signature.as_slice().try_into().ok()?) {
            return None;
        }
        let inner: Value = serde_json::from_str(signed).ok()?;
        let file = inner["file"].as_str()?;
        let plain = |sign: u8| sign.is_ascii_alphanumeric() || b"-.".contains(&sign);
        if !file.bytes().all(plain) || !file.ends_with(".exe") || file.len() > 80 {
            return None;
        }
        Some(Self {
            version: Version::read(inner["version"].as_str()?)?,
            file: file.into(),
            size: inner["size"].as_u64().filter(|size| (1..=MOST_BYTES).contains(size))?,
            sha256: hex(inner["sha256"].as_str()?)?,
            notes: inner["notes"]
                .as_str()
                .unwrap_or("")
                .chars()
                .filter(|sign| !sign.is_control())
                .take(NOTES)
                .collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_as_numbers() {
        let of = |text| Version::read(text).unwrap();
        assert!(of("0.10.0") > of("0.9.9") && of("1.0.0") > of("0.99.0") && of("1.2.3") == of("1.2.3"));
        assert_eq!(of("1.20.3").to_string(), "1.20.3");
        for wrong in ["", "1", "1.2", "1.2.3.4", "1.2.x", "1..3", "-1.2.3", "+1.2.3", "1.2.3 ", "9999999.0.0"] {
            assert_eq!(Version::read(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn bytes_from_text() {
        assert_eq!(hex("00ffA1\n"), Some([0, 255, 161]));
        assert_eq!(hex::<3>("00ff"), None);
        assert_eq!(hex::<2>("00+f"), None);
    }
}
