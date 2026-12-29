//! The Credential Manager of Windows. It locks each text with the user's own sign-in.

use windows::Win32::Security::Credentials::{
    CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredEnumerateW, CredFree, CredReadW,
    CredWriteW,
};
use windows::core::{HSTRING, PWSTR};

/// `owner` keeps two Melofys with different data apart.
pub fn read(owner: &str, name: &str) -> Option<String> {
    let mut found: *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: Windows fills in one credential, which is copied before it is given back.
    unsafe {
        CredReadW(&target(owner, name), CRED_TYPE_GENERIC, None, &mut found).ok()?;
        let (start, size) = ((*found).CredentialBlob, (*found).CredentialBlobSize as usize);
        let bytes = if start.is_null() { Vec::new() } else { std::slice::from_raw_parts(start, size).to_vec() };
        CredFree(found.cast());
        String::from_utf8(bytes).ok()
    }
}

/// False if Windows refuses, for example because the text is longer than 2,560 bytes.
pub fn write(owner: &str, name: &str, value: &str) -> bool {
    let (target, mut value) = (target(owner, name), value.as_bytes().to_vec());
    let credential = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target.as_ptr().cast_mut()),
        CredentialBlobSize: value.len() as u32,
        CredentialBlob: value.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    // SAFETY: everything the structure points to lives until the call has ended.
    unsafe { CredWriteW(&credential, 0).is_ok() }
}

pub fn forget(owner: &str, name: &str) {
    // SAFETY: the name lives until the call has ended. A missing entry is no problem.
    let _ = unsafe { CredDeleteW(&target(owner, name), CRED_TYPE_GENERIC, None) };
}

/// Everything that this owner has stored.
pub fn forget_all(owner: &str) {
    let (mut count, mut list): (u32, *mut *mut CREDENTIALW) = (0, std::ptr::null_mut());
    // SAFETY: Windows fills in a list of `count` credentials, which is read before it is given back.
    unsafe {
        if CredEnumerateW(&target(owner, "*"), None, &mut count, &mut list).is_err() {
            return;
        }
        for credential in std::slice::from_raw_parts(list, count as usize) {
            let _ = CredDeleteW((**credential).TargetName, CRED_TYPE_GENERIC, None);
        }
        CredFree(list.cast());
    }
}

fn target(owner: &str, name: &str) -> HSTRING {
    HSTRING::from(format!("{owner}/{name}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kept_and_forgotten() {
        let owner = format!("Melofy-test-{}", std::process::id());
        assert_eq!(read(&owner, "a"), None);
        assert!(write(&owner, "a", "first") && write(&owner, "a", "zwei €"));
        assert_eq!(read(&owner, "a").as_deref(), Some("zwei €"));
        forget(&owner, "a");
        assert_eq!(read(&owner, "a"), None);
    }
}
