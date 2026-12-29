//! Wishes and state of the system that decide how much Melofy may move.

use std::time::Duration;

use windows::Win32::Foundation::FILETIME;
use windows::Win32::Foundation::{GlobalFree, HANDLE};
use windows::Win32::Graphics::Gdi::{DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTimePreciseAsFileTime};
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETCLIENTAREAANIMATION, SW_SHOWNORMAL, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::{BOOL, HSTRING, PCWSTR, w};

/// Puts a text where Ctrl+V finds it. False if another program holds the clipboard.
pub fn copy(text: &str) -> bool {
    let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
    // SAFETY: the memory is as large as the text and is written while it is locked. After
    // `SetClipboardData` has accepted it, it belongs to Windows; otherwise it is freed here.
    unsafe {
        if OpenClipboard(None).is_err() {
            return false;
        }
        let given = EmptyClipboard().is_ok()
            && GlobalAlloc(GMEM_MOVEABLE, units.len() * 2).is_ok_and(|memory| {
                let place = GlobalLock(memory);
                if !place.is_null() {
                    std::ptr::copy_nonoverlapping(units.as_ptr(), place.cast(), units.len());
                    let _ = GlobalUnlock(memory);
                }
                let taken =
                    !place.is_null() && SetClipboardData(u32::from(CF_UNICODETEXT.0), Some(HANDLE(memory.0))).is_ok();
                if !taken {
                    let _ = GlobalFree(Some(memory));
                }
                taken
            });
        let _ = CloseClipboard();
        given
    }
}

/// Shows a page in the user's own browser. Only addresses that begin with https are opened.
pub fn open_page(address: &str) -> bool {
    if !address.starts_with("https://") || address.contains(|sign: char| sign.is_control() || sign == '"') {
        return false;
    }
    // SAFETY: the address lives until the call has ended. Windows starts the browser itself.
    let opened = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(address), None, None, SW_SHOWNORMAL) };
    // Numbers up to 32 are errors.
    opened.0 as usize > 32
}

/// True if the user turned off "Animation effects" in Windows. False if unknown,
/// since that is the Windows default.
pub fn reduced_motion() -> bool {
    let mut enabled = BOOL(1);
    // SAFETY: this query writes one BOOL to the given place.
    let asked = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut enabled).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    asked.is_ok() && !enabled.as_bool()
}

/// True if the user chose light colours for programs under "Personalisation". False if unknown.
pub fn light_apps() -> bool {
    let (mut light, mut size) = (0_u32, size_of::<u32>() as u32);
    // SAFETY: the query writes at most `size` bytes, one number, to the given place.
    let asked = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut light).cast()),
            Some(&mut size),
        )
    };
    asked.is_ok() && light == 1
}

/// Pixels of the main screen, whatever its scaling. 0 if unknown.
pub fn screen_pixels() -> u32 {
    let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    // SAFETY: the function fills the structure, whose size is stated in it.
    let known = unsafe { EnumDisplaySettingsW(PCWSTR::null(), ENUM_CURRENT_SETTINGS, &raw mut mode) };
    if known.as_bool() { mode.dmPelsWidth * mode.dmPelsHeight } else { 0 }
}

/// 0 to 23, in the time zone of the user.
pub fn local_hour() -> u16 {
    // SAFETY: the function has no conditions.
    unsafe { GetLocalTime() }.wHour
}

/// Time since Windows created this process, loading of the program included.
pub fn since_process_start() -> Option<Duration> {
    let (mut created, mut other) = (FILETIME::default(), [FILETIME::default(); 3]);
    let [exited, kernel, user] = &mut other;
    // SAFETY: the function fills the four structures it is given.
    let now = unsafe {
        GetProcessTimes(GetCurrentProcess(), &mut created, exited, kernel, user).ok()?;
        GetSystemTimePreciseAsFileTime()
    };
    let ticks = |time: FILETIME| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
    // One tick is 100 ns.
    Some(Duration::from_nanos(ticks(now).saturating_sub(ticks(created)) * 100))
}

/// True while Windows saves battery ("Battery saver", since 24H2 "Energy saver").
/// Cheap enough to ask every few seconds; it does not wake the device.
pub fn on_battery_saver() -> bool {
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: the function fills the structure it is given.
    let asked = unsafe { GetSystemPowerStatus(&mut status) };
    asked.is_ok() && status.SystemStatusFlag == 1
}

#[cfg(test)]
mod tests {
    #[test]
    fn answers_without_a_window() {
        println!(
            "reduced motion {}, battery saver {}, light {}",
            super::reduced_motion(),
            super::on_battery_saver(),
            super::light_apps()
        );
    }
}
