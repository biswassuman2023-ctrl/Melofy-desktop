//! Questions that Windows asks for us. Both wait for the answer, so call them on a thread of
//! their own, or before the window exists.

use std::path::PathBuf;

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Shell::{
    FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONWARNING, MB_OK, MessageBoxW};
use windows::core::HSTRING;

use crate::window::handle;

/// The folder window of Windows, in front of `owner`. `None` if the user closes it.
pub fn pick_folder(owner: Option<isize>, title: &str) -> Option<PathBuf> {
    // SAFETY: COM is started and ended on this thread, and every object is gone before the end.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).ok().ok()?;
        let picked = pick(owner.map(handle), title);
        CoUninitialize();
        picked.ok()
    }
}

unsafe fn pick(owner: Option<HWND>, title: &str) -> windows::core::Result<PathBuf> {
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST)?;
        dialog.SetTitle(&HSTRING::from(title))?;
        dialog.Show(owner)?;
        let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = PathBuf::from(HSTRING::from_wide(name.as_wide()).to_os_string());
        CoTaskMemFree(Some(name.0.cast()));
        Ok(path)
    }
}

/// For problems that keep the window from opening.
pub fn warn(title: &str, text: &str) {
    // SAFETY: both texts live until the user has closed the message.
    unsafe {
        MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(title), MB_OK | MB_ICONWARNING);
    }
}
