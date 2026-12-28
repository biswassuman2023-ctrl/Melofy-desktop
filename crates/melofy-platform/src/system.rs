//! Wishes and state of the system that decide how much Melofy may move.

use std::time::Duration;

use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::{BOOL, w};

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
