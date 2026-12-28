//! Small questions and orders for one window, given by its handle.

use std::ffi::c_void;
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DWMWINDOWATTRIBUTE, DwmGetWindowAttribute,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::WindowsAndMessaging::{
    GW_HWNDPREV, GWL_EXSTYLE, GetWindow, GetWindowLongPtrW, HWND_NOTOPMOST, HWND_TOPMOST, ICON_BIG, ICON_SMALL,
    IMAGE_ICON, IsIconic, IsWindowVisible, LR_SHARED, LoadImageW, SM_CXICON, SM_CXSMICON, SW_RESTORE,
    SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SendMessageW, SetForegroundWindow, SetWindowPos,
    ShowWindow, WM_SETICON, WS_EX_LAYERED, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TRANSPARENT,
};
use windows::core::PCWSTR;

/// A desktop has a few hundred top-level windows, most of them hidden. The limit also
/// ends the walk if the order changes while we follow it.
const MAX_WINDOWS: usize = 1000;

/// Shows the icon of the program file in the title, the taskbar and Alt+Tab. Without an icon in the
/// file, for example in tests, nothing changes.
pub fn use_program_icon(hwnd: isize) {
    // Resources are named by a number in the place of a pointer.
    const FIRST: PCWSTR = PCWSTR(std::ptr::without_provenance(1));
    // SAFETY: loads a picture of this program. Shared icons are never freed, so the window may
    // keep them as long as it lives.
    unsafe {
        let Ok(program) = GetModuleHandleW(None) else { return };
        let dpi = GetDpiForWindow(handle(hwnd));
        for (kind, size) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
            let side = GetSystemMetricsForDpi(size, dpi);
            if let Ok(icon) = LoadImageW(Some(program.into()), FIRST, IMAGE_ICON, side, side, LR_SHARED) {
                SendMessageW(handle(hwnd), WM_SETICON, Some(WPARAM(kind as usize)), Some(LPARAM(icon.0 as isize)));
            }
        }
    }
}

pub(crate) fn handle(hwnd: isize) -> HWND {
    HWND(hwnd as *mut c_void)
}

/// True if drawing would be wasted: the window is minimised, hidden, on another virtual
/// desktop, or lies completely behind one single other window.
///
/// It errs on the side of drawing. Windows that may let something shine through do not
/// count as cover, and neither do several windows that only together hide this one.
pub fn is_covered_or_minimised(hwnd: isize) -> bool {
    let window = handle(hwnd);
    // SAFETY: these calls accept any handle and fail for windows that are gone.
    unsafe {
        if IsIconic(window).as_bool() || !IsWindowVisible(window).as_bool() || is_cloaked(window) {
            return true;
        }
        let Some(own) = visible_bounds(window) else {
            return false;
        };
        let mut above = window;
        for _ in 0..MAX_WINDOWS {
            match GetWindow(above, GW_HWNDPREV) {
                Ok(next) if !next.is_invalid() => above = next,
                _ => return false,
            }
            if hides(above, &own) {
                return true;
            }
        }
    }
    false
}

unsafe fn hides(other: HWND, own: &RECT) -> bool {
    const SEE_THROUGH: u32 = WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0 | WS_EX_NOREDIRECTIONBITMAP.0;
    unsafe {
        if !IsWindowVisible(other).as_bool() || IsIconic(other).as_bool() {
            return false;
        }
        if GetWindowLongPtrW(other, GWL_EXSTYLE) as u32 & SEE_THROUGH != 0 || is_cloaked(other) {
            return false;
        }
        visible_bounds(other)
            .is_some_and(|b| b.left <= own.left && b.top <= own.top && b.right >= own.right && b.bottom >= own.bottom)
    }
}

fn is_cloaked(window: HWND) -> bool {
    attribute::<u32>(window, DWMWA_CLOAKED).is_some_and(|reasons| reasons != 0)
}

/// Without the invisible resize borders, which `GetWindowRect` includes.
fn visible_bounds(window: HWND) -> Option<RECT> {
    attribute(window, DWMWA_EXTENDED_FRAME_BOUNDS)
}

fn attribute<T: Default>(window: HWND, which: DWMWINDOWATTRIBUTE) -> Option<T> {
    let mut value = T::default();
    // SAFETY: both callers ask for the type that the documentation gives for `which`.
    unsafe {
        DwmGetWindowAttribute(window, which, (&raw mut value).cast(), size_of::<T>() as u32).ok()?;
    }
    Some(value)
}

/// Keeps the window above others, or stops doing so. Does not take the focus.
pub fn set_topmost(hwnd: isize, topmost: bool) -> bool {
    let place = if topmost { HWND_TOPMOST } else { HWND_NOTOPMOST };
    // SAFETY: changes only the order of a window, whose handle may be stale.
    unsafe { SetWindowPos(handle(hwnd), Some(place), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) }.is_ok()
}

/// Puts a visible window in front of the others and gives it the keyboard, also a minimised one.
pub fn bring_to_front(hwnd: isize) {
    // SAFETY: asks and changes the state of a window, whose handle may be stale. Windows may refuse
    // the front to a program that the user is not working with; then the taskbar shows it.
    unsafe {
        if IsIconic(handle(hwnd)).as_bool() {
            let _ = ShowWindow(handle(hwnd), SW_RESTORE);
        }
        let _ = SetForegroundWindow(handle(hwnd));
    }
}

/// Shows a window, also a minimised one, and leaves the focus where it is.
pub fn show_without_activating(hwnd: isize) {
    // SAFETY: see above. The result says whether it was visible before, not success.
    let _ = unsafe { ShowWindow(handle(hwnd), SW_SHOWNOACTIVATE) };
}
