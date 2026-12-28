//! An own title area on a window that stays an ordinary window for Windows.
//!
//! The window keeps its normal style, so shadow, resize borders, animations, Win+arrows
//! and Snap come from Windows. Only the caption goes, by answering `WM_NCCALCSIZE`. The
//! interface draws its own buttons and tells this module where they are; Windows then
//! treats those places as real caption buttons.
//!
//! After Microsoft's "Custom Window Frame Using DWM" (learn.microsoft.com,
//! win32/dwm/customframe) and "Support snap layouts for desktop apps on Windows 11"
//! (windows/apps/desktop/modernize/ui/apply-snap-layout-menu), which asks for
//! `HTMAXBUTTON` over the maximise button.

use crate::window::handle;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMSBT_NONE, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DEFAULT, DWMWCP_DONOTROUND, DWMWINDOWATTRIBUTE,
    DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, ScreenToClient,
};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Shell::{
    ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETAUTOHIDEBAREX, APPBARDATA, DefSubclassProc,
    RemoveWindowSubclass, SHAppBarMessage, SetWindowSubclass,
};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Any number that no other subclass of the same function uses.
const SUBCLASS_ID: usize = 0x4D45_4C4F; // "MELO"

/// A rectangle in physical pixels, measured from the top left corner of the client area.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    fn contains(&self, x: i32, y: i32) -> bool {
        let (dx, dy) = (i64::from(x) - i64::from(self.x), i64::from(y) - i64::from(self.y));
        (0..i64::from(self.width)).contains(&dx) && (0..i64::from(self.height)).contains(&dy)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Minimise,
    Maximise,
    Close,
}

/// Places the interface has drawn. To be given again after each change of layout or scale.
#[derive(Clone, Debug, Default)]
pub struct Regions {
    /// Moves the window; double click maximises, right click opens the window menu.
    pub drag: Vec<Rect>,
    /// Controls that lie inside `drag` and must get their clicks.
    pub controls: Vec<Rect>,
    pub minimise: Option<Rect>,
    pub maximise: Option<Rect>,
    pub close: Option<Rect>,
}

/// What the interface needs to draw its buttons. It gets no mouse events over them,
/// because they count as part of the frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameState {
    pub hovered: Option<Button>,
    /// Set while the left button is held down on the same button.
    pub pressed: Option<Button>,
    pub maximised: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    /// Square window corners instead of the choice of Windows (round in Windows 11).
    pub square_corners: bool,
}

/// The installed frame. It may be dropped; the window keeps the frame until it closes.
pub struct Frame {
    inner: Rc<Inner>,
}

type StateCallback = Rc<dyn Fn(FrameState)>;

struct Inner {
    window: Cell<HWND>,
    regions: RefCell<Regions>,
    state: Cell<FrameState>,
    callback: RefCell<Option<StateCallback>>,
    /// True while the toolkit answers `WM_DPICHANGED`; see `on_position_changing`.
    scaling: Cell<bool>,
}

/// Removes the caption of `hwnd` and keeps the size of its client area.
///
/// Must be called on the thread that owns the window, once per window.
pub fn install(hwnd: isize, options: Options) -> windows::core::Result<Frame> {
    let window = handle(hwnd);
    let inner = Rc::new(Inner {
        window: Cell::new(window),
        regions: RefCell::default(),
        state: Cell::default(),
        callback: RefCell::default(),
        scaling: Cell::new(false),
    });
    set_look(window, options);
    // SAFETY: the pointer owns one reference, which `WM_NCDESTROY` gives back.
    unsafe {
        let mut client = RECT::default();
        GetClientRect(window, &mut client)?;
        let data = Rc::into_raw(inner.clone());
        if !SetWindowSubclass(window, Some(procedure), SUBCLASS_ID, data as usize).as_bool() {
            drop(Rc::from_raw(data));
            return Err(windows::core::Error::from_thread());
        }
        if IsZoomed(window).as_bool() {
            refresh_frame(window)?;
        } else {
            resize_client(window, client.right, client.bottom)?;
        }
    }
    inner.update(|state| state.maximised = inner.is_maximised());
    Ok(Frame { inner })
}

impl Frame {
    pub fn set_regions(&self, regions: Regions) {
        *self.inner.regions.borrow_mut() = regions;
    }

    /// Called on the interface thread, from inside the window procedure, on each change.
    pub fn on_state(&self, callback: impl Fn(FrameState) + 'static) {
        *self.inner.callback.borrow_mut() = Some(Rc::new(callback));
    }

    pub fn state(&self) -> FrameState {
        self.inner.state.get()
    }

    /// Presses a caption button, for the keyboard and for screen readers.
    pub fn press(&self, button: Button) {
        self.inner.press(button);
    }

    /// Sets the client area in physical pixels. To be used instead of the toolkit's own
    /// function, which would add the height of the caption that no longer exists.
    pub fn set_client_size(&self, width: i32, height: i32) -> windows::core::Result<()> {
        // SAFETY: works on the window this frame belongs to; fails if it is gone.
        unsafe { resize_client(self.inner.window.get(), width, height) }
    }
}

fn set_look(window: HWND, options: Options) {
    let corners = if options.square_corners { DWMWCP_DONOTROUND } else { DWMWCP_DEFAULT };
    // Windows 10 does not know all of these. It answers with an error and stays as it is.
    set_attribute(window, DWMWA_USE_IMMERSIVE_DARK_MODE, 1);
    set_attribute(window, DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_NONE.0);
    set_attribute(window, DWMWA_WINDOW_CORNER_PREFERENCE, corners.0);
}

fn set_attribute(window: HWND, which: DWMWINDOWATTRIBUTE, value: i32) {
    // SAFETY: all three attributes are four bytes long.
    let _ = unsafe { DwmSetWindowAttribute(window, which, (&raw const value).cast(), 4) };
}

unsafe fn refresh_frame(window: HWND) -> windows::core::Result<()> {
    let keep = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
    unsafe { SetWindowPos(window, None, 0, 0, 0, 0, keep | SWP_FRAMECHANGED) }
}

unsafe fn resize_client(window: HWND, width: i32, height: i32) -> windows::core::Result<()> {
    let border = standard_frame(window);
    let outer = (width + border.right - border.left, height + border.bottom);
    let keep = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
    unsafe { SetWindowPos(window, None, 0, 0, outer.0, outer.1, keep | SWP_FRAMECHANGED) }
}

/// The frame Windows would draw around an empty client area: left and top are negative.
/// `-top` is the height of the caption with its border, which this module removes.
fn standard_frame(window: HWND) -> RECT {
    let mut rect = RECT::default();
    // SAFETY: plain queries. On failure the rectangle stays empty.
    unsafe {
        let style = WINDOW_STYLE(GetWindowLongPtrW(window, GWL_STYLE) as u32);
        let extended = WINDOW_EX_STYLE(GetWindowLongPtrW(window, GWL_EXSTYLE) as u32);
        let _ = AdjustWindowRectExForDpi(
            &mut rect,
            style,
            false,
            extended,
            GetDpiForWindow(window),
        );
    }
    rect
}

/// Thickness of the resize border: the visible line and the invisible part around it.
fn border_height(window: HWND) -> (i32, i32) {
    // SAFETY: plain queries.
    unsafe {
        let dpi = GetDpiForWindow(window);
        (GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi), GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi))
    }
}

impl Inner {
    fn is_maximised(&self) -> bool {
        // SAFETY: plain query.
        unsafe { IsZoomed(self.window.get()).as_bool() }
    }

    /// Toolkits remove the caption style for full screen; then there is nothing to change.
    fn has_caption(&self) -> bool {
        // SAFETY: plain query.
        let style = unsafe { GetWindowLongPtrW(self.window.get(), GWL_STYLE) } as u32;
        style & WS_CAPTION.0 == WS_CAPTION.0
    }

    fn update(&self, change: impl FnOnce(&mut FrameState)) {
        let mut state = self.state.get();
        change(&mut state);
        if state != self.state.replace(state) {
            // Cloned first, so that the callback may replace itself or set regions.
            let callback = self.callback.borrow().clone();
            if let Some(callback) = callback {
                callback(state);
            }
        }
    }

    fn press(&self, button: Button) {
        let command = match button {
            Button::Minimise => SC_MINIMIZE,
            Button::Maximise if self.is_maximised() => SC_RESTORE,
            Button::Maximise => SC_MAXIMIZE,
            Button::Close => SC_CLOSE,
        };
        // Posted, because the window may disappear while it is handled.
        // SAFETY: goes to our own window and carries no pointers.
        let _ = unsafe {
            PostMessageW(
                Some(self.window.get()),
                WM_SYSCOMMAND,
                WPARAM(command as usize),
                LPARAM(0),
            )
        };
    }

    fn button_at(&self, x: i32, y: i32) -> Option<Button> {
        let regions = self.regions.borrow();
        [
            (regions.close, Button::Close),
            (regions.maximise, Button::Maximise),
            (regions.minimise, Button::Minimise),
        ]
        .into_iter()
        .find(|(rect, _)| rect.is_some_and(|rect| rect.contains(x, y)))
        .map(|(_, button)| button)
    }

    /// `x` and `y` lie inside the client area.
    fn hit_client(&self, x: i32, y: i32) -> u32 {
        let button = self.button_at(x, y);
        if self.has_caption() && !self.is_maximised() {
            // The upper border has no place outside the client area any more. Over the
            // buttons only its visible part counts, to leave them a full click target.
            let (line, padding) = border_height(self.window.get());
            if y < if button.is_some() { line } else { line + padding } {
                return HTTOP;
            }
        }
        if let Some(button) = button {
            return match button {
                Button::Minimise => HTMINBUTTON,
                Button::Maximise => HTMAXBUTTON,
                Button::Close => HTCLOSE,
            };
        }
        let regions = self.regions.borrow();
        let over = |rects: &[Rect]| rects.iter().any(|rect| rect.contains(x, y));
        if self.has_caption() && over(&regions.drag) && !over(&regions.controls) {
            HTCAPTION
        } else {
            HTCLIENT
        }
    }

    /// Lets Windows compute the borders, then gives the caption's place to the client.
    unsafe fn on_calculate_size(&self, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        let window = self.window.get();
        // With both values of `wparam` the data begins with the rectangle in question.
        let rect = lparam.0 as *mut RECT;
        // SAFETY: Windows passes a valid pointer with this message.
        unsafe {
            let top = (*rect).top;
            let result = DefSubclassProc(window, WM_NCCALCSIZE, wparam, lparam);
            (*rect).top = top;
            if self.is_maximised() {
                // A maximised window is larger than the screen by its borders.
                let (line, padding) = border_height(window);
                (*rect).top += line + padding;
                leave_room_for_hidden_taskbar(window, &mut *rect);
            }
            result
        }
    }

    /// winit adds the caption to a wished minimum and maximum size.
    unsafe fn on_size_limits(&self, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        // SAFETY: Windows passes a valid pointer with this message.
        unsafe {
            let limits = &mut *(lparam.0 as *mut MINMAXINFO);
            let before = (limits.ptMinTrackSize.y, limits.ptMaxTrackSize.y);
            let result = DefSubclassProc(self.window.get(), WM_GETMINMAXINFO, wparam, lparam);
            let caption = -standard_frame(self.window.get()).top;
            if self.has_caption() {
                if limits.ptMinTrackSize.y != before.0 {
                    limits.ptMinTrackSize.y -= caption;
                }
                if limits.ptMaxTrackSize.y != before.1 {
                    limits.ptMaxTrackSize.y -= caption;
                }
            }
            result
        }
    }

    /// winit computes the new outer size after a change of scale with a caption, so the
    /// window would grow by one caption each time it moves to another monitor.
    unsafe fn on_position_changing(&self, lparam: LPARAM) {
        if self.scaling.get() && self.has_caption() && !self.is_maximised() {
            // SAFETY: Windows passes a valid pointer with this message.
            let position = unsafe { &mut *(lparam.0 as *mut WINDOWPOS) };
            if !position.flags.contains(SWP_NOSIZE) {
                position.cy += standard_frame(self.window.get()).top;
            }
        }
    }

    /// Mouse messages over our buttons. `None` if Windows shall handle the message.
    fn on_frame_mouse(&self, message: u32, wparam: WPARAM) -> Option<LRESULT> {
        let button = match wparam.0 as u32 {
            HTMINBUTTON => Some(Button::Minimise),
            HTMAXBUTTON => Some(Button::Maximise),
            HTCLOSE => Some(Button::Close),
            _ => None,
        };
        match message {
            // Windows itself must see moves too: it opens Snap Layouts and reports
            // when the mouse leaves the frame.
            WM_NCMOUSEMOVE => {
                self.update(|state| {
                    state.hovered = button;
                    state.pressed = state.pressed.filter(|pressed| Some(*pressed) == button);
                });
                None
            }
            // Not passed on: Windows would draw its old buttons and wait for the release.
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if button.is_some() => {
                self.update(|state| state.pressed = button);
                Some(LRESULT(0))
            }
            WM_NCLBUTTONUP if button.is_some() => {
                let pressed = self.state.get().pressed;
                self.update(|state| state.pressed = None);
                if let Some(button) = pressed.filter(|_| pressed == button) {
                    self.press(button);
                }
                Some(LRESULT(0))
            }
            _ => None,
        }
    }
}

/// A hidden taskbar only comes back if a maximised window leaves it a line at its edge.
/// Two pixels, since one is lost to rounding on some scales.
fn leave_room_for_hidden_taskbar(window: HWND, rect: &mut RECT) {
    const LINE: i32 = 2;
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: both structures carry their size, as the functions demand.
    unsafe {
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return;
        }
        let hidden_at = |edge: u32| {
            let mut data = APPBARDATA {
                cbSize: size_of::<APPBARDATA>() as u32,
                uEdge: edge,
                rc: info.rcMonitor,
                ..Default::default()
            };
            SHAppBarMessage(ABM_GETAUTOHIDEBAREX, &mut data) != 0
        };
        if hidden_at(ABE_BOTTOM) {
            rect.bottom -= LINE;
        }
        if hidden_at(ABE_TOP) {
            rect.top += LINE;
        }
        if hidden_at(ABE_LEFT) {
            rect.left += LINE;
        }
        if hidden_at(ABE_RIGHT) {
            rect.right -= LINE;
        }
    }
}

/// Screen coordinates in a message are two signed 16-bit numbers.
fn point_of(lparam: LPARAM) -> POINT {
    POINT { x: i32::from(lparam.0 as i16), y: i32::from((lparam.0 >> 16) as i16) }
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    data: usize,
) -> LRESULT {
    let pointer = data as *const Inner;
    // SAFETY: `install` stored this pointer with one reference of its own. Another one is
    // taken for the time of the call, since a callback may close the window.
    let inner = unsafe {
        Rc::increment_strong_count(pointer);
        Rc::from_raw(pointer)
    };
    let pass_on = || unsafe { DefSubclassProc(window, message, wparam, lparam) };
    match message {
        WM_NCCALCSIZE if inner.has_caption() => unsafe {
            inner.on_calculate_size(wparam, lparam)
        },
        WM_NCHITTEST => {
            let result = pass_on();
            let mut point = point_of(lparam);
            if result.0 != HTCLIENT as isize
                || !unsafe { ScreenToClient(window, &mut point) }.as_bool()
            {
                return result;
            }
            LRESULT(inner.hit_client(point.x, point.y) as isize)
        }
        WM_NCMOUSEMOVE | WM_NCLBUTTONDOWN | WM_NCLBUTTONUP | WM_NCLBUTTONDBLCLK => {
            inner.on_frame_mouse(message, wparam).unwrap_or_else(pass_on)
        }
        WM_NCMOUSELEAVE | WM_MOUSEMOVE | WM_MOUSELEAVE => {
            inner.update(|state| (state.hovered, state.pressed) = (None, None));
            pass_on()
        }
        WM_GETMINMAXINFO => unsafe { inner.on_size_limits(wparam, lparam) },
        WM_WINDOWPOSCHANGING => {
            unsafe { inner.on_position_changing(lparam) };
            pass_on()
        }
        WM_DPICHANGED => {
            inner.scaling.set(true);
            let result = pass_on();
            inner.scaling.set(false);
            result
        }
        WM_SIZE => {
            let result = pass_on();
            inner.update(|state| state.maximised = inner.is_maximised());
            result
        }
        WM_NCDESTROY => {
            let result = pass_on();
            inner.window.set(HWND::default());
            // SAFETY: gives back the reference of `install`; no message follows this one.
            unsafe {
                let _ = RemoveWindowSubclass(window, Some(procedure), SUBCLASS_ID);
                drop(Rc::from_raw(pointer));
            }
            result
        }
        _ => pass_on(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rectangles_exclude_their_far_edges() {
        let rect = Rect { x: 10, y: 0, width: 46, height: 32 };
        assert!(rect.contains(10, 0) && rect.contains(55, 31));
        assert!(!rect.contains(56, 0) && !rect.contains(9, 0) && !rect.contains(10, 32));
        assert!(!Rect { x: i32::MIN, y: 0, width: 5, height: 5 }.contains(i32::MAX, 0));
    }

    #[test]
    fn points_left_of_the_main_monitor_are_negative() {
        let point = point_of(LPARAM((40 << 16) | 0xFFF0));
        assert_eq!((point.x, point.y), (-16, 40));
    }
}
