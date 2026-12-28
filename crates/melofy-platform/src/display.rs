//! The refresh of the display that shows a window. Pictures that follow it are evenly spaced;
//! pictures that follow a timer are not.

use windows::Wdk::Graphics::Direct3D::{
    D3DKMT_CLOSEADAPTER, D3DKMT_OPENADAPTERFROMGDIDISPLAYNAME, D3DKMT_WAITFORVERTICALBLANKEVENT, D3DKMTCloseAdapter,
    D3DKMTOpenAdapterFromGdiDisplayName, D3DKMTWaitForVerticalBlankEvent,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MONITORINFOEXW, MonitorFromWindow,
};
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL};

/// Lets the calling thread go first when the computer is busy. For threads that do next to nothing
/// but must be on time.
pub fn be_punctual() {
    // SAFETY: changes only the calling thread. A refusal leaves the ordinary priority.
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL) };
}

/// One display. Belongs to no window: after a move to another display, ask again.
pub struct Display {
    adapter: u32,
    source: u32,
    monitor: isize,
}

/// The display that shows most of the window, as a number to compare.
pub fn monitor_of(window: isize) -> isize {
    // SAFETY: a wrong handle gives the nearest display, never an error.
    unsafe { MonitorFromWindow(HWND(window as *mut _), MONITOR_DEFAULTTONEAREST).0 as isize }
}

impl Display {
    pub fn of_window(window: isize) -> Option<Self> {
        let monitor = monitor_of(window);
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        let mut open = D3DKMT_OPENADAPTERFROMGDIDISPLAYNAME::default();
        // SAFETY: both structures have their documented layout, and the first states its size.
        unsafe {
            let screen = windows::Win32::Graphics::Gdi::HMONITOR(monitor as *mut _);
            GetMonitorInfoW(screen, (&raw mut info).cast::<MONITORINFO>()).ok().ok()?;
            open.DeviceName = info.szDevice;
            D3DKMTOpenAdapterFromGdiDisplayName(&mut open).ok().ok()?;
        }
        Some(Self { adapter: open.hAdapter, source: open.VidPnSourceId, monitor })
    }

    pub fn monitor(&self) -> isize {
        self.monitor
    }

    /// Sleeps until the display begins its next refresh. False if it has none, for example
    /// because it is switched off; then this returns at once.
    pub fn wait(&self) -> bool {
        let wait = D3DKMT_WAITFORVERTICALBLANKEVENT { hAdapter: self.adapter, hDevice: 0, VidPnSourceId: self.source };
        // SAFETY: the adapter is open as long as this value lives.
        unsafe { D3DKMTWaitForVerticalBlankEvent(&wait).is_ok() }
    }
}

impl Drop for Display {
    fn drop(&mut self) {
        // SAFETY: closes what `of_window` opened, once.
        let _ = unsafe { D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: self.adapter }) };
    }
}
