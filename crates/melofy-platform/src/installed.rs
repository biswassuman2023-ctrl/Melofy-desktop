//! What Windows knows about an installed Melofy: its entry under "Installed apps", its place in the
//! Start menu, and the name by which the media controls call it. All of it belongs to one user.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{CloseHandle, ERROR_FILE_NOT_FOUND, PROPERTYKEY, WAIT_OBJECT_0};
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, IPersistFile,
};
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::{IShellLinkW, SetCurrentProcessExplicitAppUserModelID, ShellLink};
use windows::core::{HSTRING, Interface, Result, w};

const NAME_OF_APP: windows::core::PCWSTR = w!("Melofy.Desktop");
const ENTRY: windows::core::PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Melofy");

/// One value of the entry.
pub enum Value<'a> {
    Text(&'a str),
    Number(u32),
}

pub fn write_entry(values: &[(&str, Value)]) -> Result<()> {
    for (name, value) in values {
        let name = HSTRING::from(*name);
        let (kind, bytes) = match value {
            Value::Text(text) => {
                (REG_SZ, text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<_>>())
            }
            Value::Number(number) => (REG_DWORD, number.to_le_bytes().to_vec()),
        };
        let start = Some(bytes.as_ptr().cast());
        // SAFETY: texts end with a zero, and the length is that of the bytes.
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, ENTRY, &name, kind.0, start, bytes.len() as u32) }.ok()?;
    }
    Ok(())
}

pub fn remove_entry() -> Result<()> {
    // SAFETY: the name is a constant. Only the entry of Melofy goes.
    let gone = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, ENTRY) };
    if gone == ERROR_FILE_NOT_FOUND { Ok(()) } else { gone.ok() }
}

/// A text of the entry.
pub fn read_entry(name: &str) -> Option<String> {
    let mut text = [0u16; 1024];
    let mut bytes = size_of_val(&text) as u32;
    let (name, start) = (HSTRING::from(name), Some(text.as_mut_ptr().cast()));
    // SAFETY: at most `bytes` bytes are written, with a zero at the end.
    unsafe { RegGetValueW(HKEY_CURRENT_USER, ENTRY, &name, RRF_RT_REG_SZ, None, start, Some(&mut bytes)) }.ok().ok()?;
    let end = text.iter().position(|sign| *sign == 0).unwrap_or(text.len());
    Some(String::from_utf16_lossy(&text[..end]))
}

/// The folder in which Melofy is installed.
pub fn folder() -> Option<PathBuf> {
    read_entry("InstallLocation").map(PathBuf::from).filter(|folder| folder.is_absolute())
}

/// True if the running program is the installed one, and not a copy elsewhere.
pub fn is_this() -> bool {
    let own = std::env::current_exe().ok().and_then(|program| program.parent()?.canonicalize().ok());
    own.is_some() && own == folder().and_then(|folder| folder.canonicalize().ok())
}

/// Tells Windows that this program is the one with the shortcut in the Start menu, whose name and
/// icon it then uses. To be called before the first window.
pub fn use_name() {
    // SAFETY: the name is a constant.
    let _ = unsafe { SetCurrentProcessExplicitAppUserModelID(NAME_OF_APP) };
}

/// A shortcut to `program`, with the name that [`use_name`] gives.
pub fn write_shortcut(at: &Path, program: &Path) -> Result<()> {
    // SAFETY: every object belongs to this thread and is given back at the end.
    unsafe {
        // An error means that the thread uses COM in another way, which is as good for this.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(program))?;
        if let Some(folder) = program.parent() {
            link.SetWorkingDirectory(&HSTRING::from(folder))?;
        }
        link.SetDescription(w!("Music from YouTube Music and from this computer"))?;
        let store: IPropertyStore = link.cast()?;
        let name: PROPERTYKEY = PKEY_AppUserModel_ID;
        store.SetValue(&name, &PROPVARIANT::from("Melofy.Desktop"))?;
        store.Commit()?;
        link.cast::<IPersistFile>()?.Save(&HSTRING::from(at), true)
    }
}

/// Waits until a program has ended. True if it has, or if there is none.
pub fn wait_for(process: u32, longest: std::time::Duration) -> bool {
    // SAFETY: the handle is closed again.
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE, false, process) else { return true };
        let ended = WaitForSingleObject(handle, longest.as_millis() as u32) == WAIT_OBJECT_0;
        let _ = CloseHandle(handle);
        ended
    }
}
