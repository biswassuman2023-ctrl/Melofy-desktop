//! Tests the frame on a real Slint window, prints the results and closes by itself.
//!
//! `cargo run -p melofy-platform --example frame_check [-- --stay <seconds>]`
//! With `--stay` it skips the tests and stays open, for tools/uia-*.ps1 and window-keys.ps1.

use melofy_platform::frame::{self, Button, Frame, Options, Rect, Regions};
use melofy_platform::{system, window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::{ComponentHandle, Timer, TimerMode};
use std::{cell::RefCell, ffi::c_void, rc::Rc, time::Duration};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::*;

slint::slint! {
    #[edition = "1.19"]
    component CaptionButton inherits Rectangle {
        in property <string> name;
        in property <bool> hovered;
        width: 46px;
        height: 32px;
        background: hovered ? #421C37 : transparent;
        accessible-role: button;
        accessible-label: name;
        Text { text: root.name; color: #FFF0F6; font-size: 9px; }
    }

    export component FrameCheck inherits Window {
        in property <int> hovered: -1;
        in-out property <string> last-key: "none";
        in-out property <bool> shuffle;
        out property <length> bar-height: 48px;
        title: "Melofy frame check";
        background: #270D20;
        preferred-width: 640px;
        preferred-height: 400px;
        min-width: 480px;
        min-height: 300px;
        forward-focus: keys;
        keys := FocusScope {
            accessible-role: text-input;
            accessible-label: "Key receiver";
            accessible-value: root.last-key;
            key-pressed(event) => {
                root.last-key = (event.modifiers.control ? "ctrl " : "")
                    + (event.modifiers.shift ? "shift " : "")
                    + (event.modifiers.alt ? "alt " : "")
                    + (event.text == Key.F11 ? "F11" : event.text == Key.LeftArrow ? "left"
                        : event.text == Key.Tab ? "tab" : event.text);
                accept
            }
        }
        HorizontalLayout {
            height: 32px;
            y: 0;
            alignment: end;
            CaptionButton { name: "Minimise"; hovered: root.hovered == 0; }
            CaptionButton { name: "Maximise"; hovered: root.hovered == 1; }
            CaptionButton { name: "Close"; hovered: root.hovered == 2; }
        }
        Rectangle {
            y: 80px; x: 20px; width: 120px; height: 32px;
            background: root.shuffle ? #D95B96 : #421C37;
            accessible-role: switch;
            accessible-label: "Shuffle";
            accessible-checkable: true;
            accessible-checked: root.shuffle;
        }
        for name[index] in ["Paper Lanterns", "Salt"]: Rectangle {
            y: 130px + index * 43px; x: 20px; width: 300px; height: 40px;
            background: #34152B;
            accessible-role: list-item;
            accessible-label: name;
            accessible-item-index: index;
            accessible-item-selectable: true;
            accessible-item-selected: index == 0;
            Text { text: name; color: #FFF0F6; }
        }
    }
}

const FRAME_CLASSES: &[(&str, u32)] = &[
    ("client", HTCLIENT),
    ("caption", HTCAPTION),
    ("minimise", HTMINBUTTON),
    ("maximise", HTMAXBUTTON),
    ("close", HTCLOSE),
    ("left", HTLEFT),
    ("right", HTRIGHT),
    ("top", HTTOP),
    ("bottom", HTBOTTOM),
    ("top left", HTTOPLEFT),
    ("top right", HTTOPRIGHT),
    ("bottom left", HTBOTTOMLEFT),
    ("bottom right", HTBOTTOMRIGHT),
];

/// The window under test, with the questions the tests ask about it.
struct Probe {
    hwnd: HWND,
    failures: u32,
}

impl Probe {
    fn check(&mut self, what: &str, passed: bool, seen: impl std::fmt::Debug) {
        self.failures += u32::from(!passed);
        println!("{} {what}: {seen:?}", if passed { "ok  " } else { "FAIL" });
    }

    fn outer(&self) -> RECT {
        let mut rect = RECT::default();
        unsafe { GetWindowRect(self.hwnd, &mut rect) }.unwrap();
        rect
    }

    fn client(&self) -> (i32, i32) {
        let mut rect = RECT::default();
        unsafe { GetClientRect(self.hwnd, &mut rect) }.unwrap();
        (rect.right, rect.bottom)
    }

    /// Distances between window edge and client area: left, top, right, bottom.
    fn borders(&self) -> [i32; 4] {
        let (outer, (width, height)) = (self.outer(), self.client());
        let mut origin = POINT::default();
        let _ = unsafe { ClientToScreen(self.hwnd, &mut origin) };
        [
            origin.x - outer.left,
            origin.y - outer.top,
            outer.right - origin.x - width,
            outer.bottom - origin.y - height,
        ]
    }

    fn send(&self, message: u32, wparam: usize, x: i32, y: i32) -> isize {
        let place = LPARAM(((y as u16 as isize) << 16) | x as u16 as isize);
        unsafe { SendMessageW(self.hwnd, message, Some(WPARAM(wparam)), Some(place)) }.0
    }

    /// Asks what lies at a point of the client area; negative numbers reach the borders.
    fn hit(&self, x: i32, y: i32) -> &'static str {
        let mut point = POINT { x, y };
        let _ = unsafe { ClientToScreen(self.hwnd, &mut point) };
        let code = self.send(WM_NCHITTEST, 0, point.x, point.y);
        let known = FRAME_CLASSES.iter().find(|(_, value)| *value as isize == code);
        known.map_or("other", |(name, _)| name)
    }

    fn expect_hit(&mut self, what: &str, x: i32, y: i32, wanted: &str) {
        let seen = self.hit(x, y);
        self.check(&format!("hit {what}"), seen == wanted, seen);
    }
}

fn raw_handle(window: &slint::Window) -> Option<isize> {
    match window.window_handle().window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
        _ => None,
    }
}

/// The places of the interface above, in physical pixels.
fn regions(ui: &FrameCheck) -> Regions {
    let scale = ui.window().scale_factor();
    let width = ui.window().size().width as i32;
    let px = |logical: f32| (logical * scale).round() as i32;
    let button = |from_right: f32| {
        Some(Rect { x: width - px(from_right * 46.0), y: 0, width: px(46.0), height: px(32.0) })
    };
    Regions {
        drag: vec![Rect { x: 0, y: 0, width, height: px(ui.get_bar_height()) }],
        controls: vec![Rect { x: px(20.0), y: 0, width: px(100.0), height: px(48.0) }],
        minimise: button(3.0),
        maximise: button(2.0),
        close: button(1.0),
    }
}

fn step(number: u32, ui: &FrameCheck, frame: &Frame, probe: &mut Probe, before: &mut (i32, i32)) {
    frame.set_regions(regions(ui));
    let (width, height) = probe.client();
    let px = |logical: f32| (logical * ui.window().scale_factor()).round() as i32;
    match number {
        0 => {
            let borders = probe.borders();
            let even = borders[0] == borders[2] && borders[2] == borders[3];
            probe.check("borders l t r b", even && borders[1] == 0 && borders[0] > 0, borders);
            let slint_size = ui.window().size();
            let same = (slint_size.width as i32, slint_size.height as i32) == (width, height);
            probe.check("Slint knows the client size", same, (slint_size, width, height));
            let wanted = (px(640.0), px(400.0));
            probe.check("client area kept its size", (width, height) == wanted, (wanted, width, height));
            probe.expect_hit("empty title area", width / 2, px(20.0), "caption");
            probe.expect_hit("control in it", px(60.0), px(20.0), "client");
            probe.expect_hit("minimise", width - px(120.0), px(16.0), "minimise");
            probe.expect_hit("maximise", width - px(70.0), px(16.0), "maximise");
            probe.expect_hit("close", width - 1, px(16.0), "close");
            probe.expect_hit("content", width / 2, height / 2, "client");
            probe.expect_hit("upper edge", width / 2, 1, "top");
            probe.expect_hit("left border", -3, height / 2, "left");
            probe.expect_hit("right border", width + 2, height / 2, "right");
            probe.expect_hit("lower border", width / 2, height + 2, "bottom");
            probe.expect_hit("lower right corner", width + 2, height + 2, "bottom right");
            probe.expect_hit("upper left corner", -3, 1, "top left");
        }
        1 => {
            frame.set_client_size(width + 100, height + 60).unwrap();
            *before = (width + 100, height + 60);
        }
        2 => {
            probe.check("resize", (width, height) == *before, (*before, width, height));
            // Smaller than allowed: the system asks for the limits only when the user
            // drags, so the question is asked directly.
            let mut limits = MINMAXINFO::default();
            let place = (&raw mut limits) as isize;
            unsafe { SendMessageW(probe.hwnd, WM_GETMINMAXINFO, None, Some(LPARAM(place))) };
            let borders = probe.borders();
            let minimum = limits.ptMinTrackSize;
            let inner = (minimum.x - borders[0] - borders[2], minimum.y - borders[3]);
            let wanted = (px(480.0), px(300.0));
            probe.check("minimum client size", inner == wanted, (wanted, inner));
        }
        3 => {
            // Hover and click as Windows reports them, without the real mouse.
            let maximise = HTMAXBUTTON as usize;
            probe.send(WM_NCMOUSEMOVE, maximise, 0, 0);
            let hovered = frame.state();
            probe.check("hover", hovered.hovered == Some(Button::Maximise), hovered);
            probe.check("hover reached the interface", ui.get_hovered() == 1, ui.get_hovered());
            probe.send(WM_NCLBUTTONDOWN, maximise, 0, 0);
            probe.check("press", frame.state().pressed.is_some(), frame.state());
            *before = (width, height);
            probe.send(WM_NCLBUTTONUP, maximise, 0, 0);
        }
        5 => {
            probe.check("maximised by the click", frame.state().maximised, frame.state());
            let mut monitor = windows::Win32::Graphics::Gdi::MONITORINFO {
                cbSize: size_of::<windows::Win32::Graphics::Gdi::MONITORINFO>() as u32,
                ..Default::default()
            };
            unsafe {
                use windows::Win32::Graphics::Gdi::*;
                let id = MonitorFromWindow(probe.hwnd, MONITOR_DEFAULTTONEAREST);
                let _ = GetMonitorInfoW(id, &mut monitor);
            }
            let mut origin = POINT::default();
            let _ = unsafe { ClientToScreen(probe.hwnd, &mut origin) };
            let seen = [origin.x, origin.y, origin.x + width, origin.y + height];
            let work = monitor.rcWork;
            let wanted = [work.left, work.top, work.right, work.bottom];
            // Up to two pixels are left free where a taskbar hides itself.
            let fits = seen.iter().zip(wanted).all(|(seen, wanted)| (seen - wanted).abs() <= 2);
            probe.check("maximised client fills the work area", fits, (wanted, seen));
            probe.expect_hit("close in the screen corner", width - 1, 0, "close");
            probe.expect_hit("upper edge when maximised", width / 2, 0, "caption");
            frame.press(Button::Maximise);
        }
        7 => {
            probe.check("restored", !frame.state().maximised, frame.state());
            probe.check("size after restoring", (width, height) == *before, (*before, width, height));
            let dpi = unsafe { GetDpiForWindow(probe.hwnd) };
            simulate_scale(probe, dpi, dpi * 3 / 2);
        }
        8 => {
            let wanted = (before.0 * 3 / 2, before.1 * 3 / 2);
            let close = (width - wanted.0).abs() <= 1 && (height - wanted.1).abs() <= 1;
            probe.check("150 % of the former scale", close, (wanted, width, height));
            probe.check("Slint's scale", true, ui.window().scale_factor());
            probe.expect_hit("maximise after scaling", width - px(70.0), px(16.0), "maximise");
            let dpi = unsafe { GetDpiForWindow(probe.hwnd) };
            simulate_scale(probe, dpi * 3 / 2, dpi);
        }
        9 => {
            probe.check("back at the former scale", (width, height) == *before, (*before, width, height));
            let hwnd = probe.hwnd.0 as isize;
            probe.check("set topmost", window::set_topmost(hwnd, true), ());
            let covered = window::is_covered_or_minimised(hwnd);
            probe.check("a topmost window is not covered", !covered, covered);
            window::set_topmost(hwnd, false);
            frame.press(Button::Minimise);
        }
        11 => {
            let hwnd = probe.hwnd.0 as isize;
            let covered = window::is_covered_or_minimised(hwnd);
            probe.check("minimised counts as covered", covered, covered);
            window::show_without_activating(hwnd);
        }
        12 => {
            let iconic = unsafe { IsIconic(probe.hwnd) }.as_bool();
            probe.check("shown again", !iconic, iconic);
            let active = unsafe { GetForegroundWindow() } == probe.hwnd;
            probe.check("without the focus", !active, active);
            ui.window().set_fullscreen(true);
        }
        14 => {
            let borders = probe.borders();
            probe.check("full screen has no borders", borders == [0; 4], (borders, width, height));
            probe.expect_hit("title area in full screen", width / 2, px(20.0), "client");
            ui.window().set_fullscreen(false);
        }
        16 => {
            probe.check("size after full screen", (width, height) == *before, (*before, width, height));
            // Shows why the recipe forbids this function.
            ui.window().set_size(slint::PhysicalSize::new(before.0 as u32, before.1 as u32));
        }
        17 => {
            println!("     Slint's set_size({before:?}) gives {:?}", (width, height));
            println!("reduced motion {}, battery saver {}", system::reduced_motion(), system::on_battery_saver());
            println!("{} failures", probe.failures);
            // Through the frame, so that closing is tested as well.
            frame.press(Button::Close);
        }
        _ => {}
    }
}

/// Sends what Windows sends when the window moves to a monitor with another scale.
fn simulate_scale(probe: &Probe, from: u32, to: u32) {
    let outer = probe.outer();
    let scaled = |length: i32| (i64::from(length) * i64::from(to) / i64::from(from)) as i32;
    let suggested = RECT {
        right: outer.left + scaled(outer.right - outer.left),
        bottom: outer.top + scaled(outer.bottom - outer.top),
        ..outer
    };
    let both = WPARAM((to << 16 | to) as usize);
    let place = LPARAM(&raw const suggested as isize);
    unsafe { SendMessageW(probe.hwnd, WM_DPICHANGED, Some(both), Some(place)) };
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arguments: Vec<String> = std::env::args().collect();
    let stay = arguments.iter().position(|a| a == "--stay").and_then(|i| arguments.get(i + 1)?.parse().ok());
    let user_window = unsafe { GetForegroundWindow() };
    let ui = FrameCheck::new()?;
    ui.show()?;
    println!("handle right after show(): {}", raw_handle(ui.window()).is_some());

    let installed: Rc<RefCell<Option<Frame>>> = Rc::default();
    let timer = Rc::new(Timer::default());
    let mut probe = Probe { hwnd: HWND::default(), failures: 0 };
    let mut before = (0, 0);
    let mut number = 0;
    let weak = ui.as_weak();
    let again = timer.clone();
    let shown = std::time::Instant::now();
    timer.start(TimerMode::Repeated, Duration::from_millis(1), move || {
        let Some(ui) = weak.upgrade() else { return };
        let mut frame = installed.borrow_mut();
        let Some(frame) = frame.as_ref() else {
            let Some(hwnd) = raw_handle(ui.window()) else { return };
            probe.hwnd = HWND(hwnd as *mut c_void);
            println!("visible before install: {}", unsafe { IsWindowVisible(probe.hwnd) }.as_bool());
            let new = frame::install(hwnd, Options { square_corners: true }).unwrap();
            let weak = ui.as_weak();
            new.on_state(move |state| {
                if let Some(ui) = weak.upgrade() {
                    ui.set_hovered(state.hovered.map_or(-1, |button| button as i32));
                }
            });
            *frame = Some(new);
            println!("installed {:?} after show()", shown.elapsed());
            // Long enough for the animations of Windows between two steps.
            again.set_interval(Duration::from_millis(if stay.is_some() { 50 } else { 350 }));
            // Give the user's window the focus back.
            let _ = unsafe { SetForegroundWindow(user_window) };
            return;
        };
        if stay.is_none() {
            step(number, &ui, frame, &mut probe, &mut before);
            number += 1;
        } else {
            frame.set_regions(regions(&ui));
        }
    });
    if let Some(seconds) = stay {
        Timer::single_shot(Duration::from_secs(seconds), || slint::quit_event_loop().unwrap());
    }
    slint::run_event_loop()?;
    println!("closed");
    Ok(())
}
