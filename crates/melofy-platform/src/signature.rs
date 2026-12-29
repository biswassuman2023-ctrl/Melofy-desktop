//! Signatures with ECDSA on the curve P-256, checked by Windows itself.

use windows::Win32::Security::Cryptography::*;

const ECS1: u32 = 0x3153_4345;

/// `key` is the public point, X before Y; `hash` the SHA-256 of what was signed; `signature` r before s.
pub fn verify(key: &[u8; 64], hash: &[u8; 32], signature: &[u8; 64]) -> bool {
    let mut blob = Vec::with_capacity(72);
    blob.extend(ECS1.to_le_bytes());
    blob.extend(32u32.to_le_bytes());
    blob.extend(key);
    // SAFETY: Windows copies the key, which is given back below. All lengths come from slices.
    unsafe {
        let mut handle = BCRYPT_KEY_HANDLE::default();
        let made =
            BCryptImportKeyPair(BCRYPT_ECDSA_P256_ALG_HANDLE, None, BCRYPT_ECCPUBLIC_BLOB, &mut handle, &blob, 0);
        if made.is_err() {
            return false;
        }
        let good = BCryptVerifySignature(handle, None, hash, signature, BCRYPT_FLAGS(0)).is_ok();
        let _ = BCryptDestroyKey(handle);
        good
    }
}
