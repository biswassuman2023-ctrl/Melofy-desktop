//! Starting together with Windows: one line in the registry of the user, the same that the Task
//! Manager shows under "Startup apps".

use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::core::{HSTRING, PCWSTR, Result, w};

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");

/// Writes or removes the line called `name`. `switches` follow the path of this program.
pub fn set(name: &str, on: bool, switches: &str) -> Result<()> {
    if !on {
        let name = HSTRING::from(name);
        // SAFETY: both names end with a zero.
        let gone = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, &name) };
        return if gone == ERROR_FILE_NOT_FOUND { Ok(()) } else { gone.ok() };
    }
    set_program(name, &std::env::current_exe()?, switches)
}

/// The same for another program than this one.
pub fn set_program(name: &str, program: &std::path::Path, switches: &str) -> Result<()> {
    let name = HSTRING::from(name);
    let line: Vec<u16> = format!("\"{}\" {switches}", program.display()).encode_utf16().chain([0]).collect();
    let bytes = size_of_val(line.as_slice()) as u32;
    // SAFETY: the text ends with a zero, and its length is stated in bytes.
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, RUN, &name, REG_SZ.0, Some(line.as_ptr().cast()), bytes) }.ok()
}

/// The line called `name`, if there is one.
pub fn get(name: &str) -> Option<String> {
    let mut line = [0u16; 1024];
    let mut bytes = size_of_val(&line) as u32;
    // SAFETY: the function writes at most `bytes` bytes, and always a zero at the end.
    unsafe {
        let name = HSTRING::from(name);
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            &name,
            RRF_RT_REG_SZ,
            None,
            Some(line.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
        .ok()
        .ok()?;
    }
    let end = line.iter().position(|c| *c == 0).unwrap_or(line.len());
    Some(String::from_utf16_lossy(&line[..end]))
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_line_comes_and_goes() {
        let name = format!("Melofy test {}", std::process::id());
        super::set(&name, true, "--tray").unwrap();
        let line = super::get(&name).unwrap();
        super::set(&name, false, "").unwrap();
        assert!(line.starts_with('"') && line.ends_with("\" --tray"), "{line}");
        assert_eq!(super::get(&name), None);
        // Removing what is not there is no mistake.
        super::set(&name, false, "").unwrap();
    }
}
