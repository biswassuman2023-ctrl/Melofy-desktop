//! The window itself: its handle, its frame and its rates.

use std::rc::Rc;

use slint::ComponentHandle;
use slint::winit_030::{EventResult, WinitWindowAccessor, winit};

use crate::Ui;
use crate::app::App;

/// The Windows handle, once the window exists.
pub fn handle(window: &slint::Window) -> Option<isize> {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    window.with_winit_window(|window| match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
        _ => None,
    })?
}

/// Pictures per second of the display that shows the window.
pub fn refresh_rate(window: &slint::Window) -> Option<f32> {
    window
        .with_winit_window(|window| window.current_monitor()?.refresh_rate_millihertz())?
        .map(|rate| rate as f32 / 1000.0)
}

impl App {
    /// What Slint does not tell: a new theme of Windows, and the back button of a mouse.
    pub fn follow_window(self: &Rc<Self>) {
        use winit::event::{ElementState, MouseButton, WindowEvent};
        let app = Rc::downgrade(self);
        self.window.window().on_winit_window_event(move |_, event| {
            let Some(app) = app.upgrade() else { return EventResult::Propagate };
            match event {
                WindowEvent::ThemeChanged(_) => app.apply_look(),
                // Slint takes the scale of the new screen after this event.
                WindowEvent::ScaleFactorChanged { .. } => {
                    let zoom = app.on(|app, ()| app.apply_zoom());
                    slint::Timer::single_shot(std::time::Duration::ZERO, move || zoom(()));
                }
                WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Back, .. } => {
                    app.step_back();
                }
                _ => {}
            }
            EventResult::Propagate
        });
    }

    /// Replaces the caption of Windows by our own header. If that fails, the window simply
    /// keeps its ordinary caption.
    #[cfg(windows)]
    fn install_frame(self: &Rc<Self>) {
        use melofy_platform::frame::{self, Button};
        let Some(handle) = handle(self.window.window()) else { return };
        melofy_platform::window::use_program_icon(handle);
        let Ok(installed) = frame::install(handle, frame::Options::default()) else { return };
        let app = Rc::downgrade(self);
        installed.on_state(move |state| {
            // Called from inside the window procedure: only properties, nothing that asks Windows.
            if let Some(app) = app.upgrade() {
                let ui = app.ui();
                ui.set_maximised(state.maximised);
                ui.set_frame_hover(match state.hovered {
                    Some(Button::Minimise) => 1,
                    Some(Button::Maximise) => 2,
                    Some(Button::Close) => 3,
                    None => 0,
                });
            }
        });
        *self.frame.borrow_mut() = Some(installed);
        self.ui().set_own_frame(true);
        self.frame_regions();
    }

    pub fn wire_frame(self: &Rc<Self>, ui: &Ui) {
        let layout = self.on(|app, ()| app.frame_regions());
        ui.on_frame_layout(move || layout(()));
        ui.on_frame_press(self.on(|app, number: i32| app.press_frame(number)));
    }

    #[cfg(windows)]
    fn press_frame(&self, number: i32) {
        use melofy_platform::frame::Button;
        let button = match number {
            1 => Button::Minimise,
            2 => Button::Maximise,
            _ => Button::Close,
        };
        if let Some(frame) = &*self.frame.borrow() {
            frame.press(button);
        }
    }

    /// Tells Windows where the buttons and the free part of the header are.
    #[cfg(windows)]
    pub fn frame_regions(&self) {
        use melofy_platform::frame::{Rect, Regions};
        let Ok(frame) = self.frame.try_borrow() else { return };
        let Some(frame) = &*frame else { return };
        let scale = self.window.window().scale_factor();
        let rect = |x: f32, y: f32, width: f32, height: f32| Rect {
            x: (x * scale).round() as i32,
            y: (y * scale).round() as i32,
            width: (width * scale).round() as i32,
            height: (height * scale).round() as i32,
        };
        let (x, y) = (self.window.get_frame_x(), self.window.get_frame_y());
        let button = |number: f32| Some(rect(x + 44.0 * number, y, 44.0, 34.0));
        let window = &self.window;
        let free = [window.get_drag_a(), window.get_drag_b(), window.get_drag_c()];
        frame.set_regions(Regions {
            drag: free
                .iter()
                .filter(|area| area.width > 0.0 && area.height > 0.0)
                .map(|area| rect(area.x, area.y, area.width, area.height))
                .collect(),
            controls: Vec::new(),
            minimise: button(0.0),
            maximise: button(1.0),
            close: button(2.0),
        });
    }

    #[cfg(not(windows))]
    pub fn frame_regions(&self) {}
    #[cfg(not(windows))]
    fn press_frame(&self, _number: i32) {}
    #[cfg(not(windows))]
    fn install_frame(self: &Rc<Self>) {}

    /// Size of the content in physical pixels. With our own frame, the function of the toolkit
    /// would add the height of the caption that no longer exists.
    pub fn resize(&self, width: u32, height: u32) {
        #[cfg(windows)]
        if let Some(frame) = &*self.frame.borrow()
            && frame.set_client_size(width as i32, height as i32).is_ok()
        {
            return;
        }
        self.window.window().set_size(slint::PhysicalSize::new(width, height));
    }

    /// Runs `then` with the frame in place. Windows knows the window only after the event loop
    /// has begun, so this looks again until it does.
    pub fn when_ready(self: &Rc<Self>, then: impl FnOnce(&Rc<App>) + 'static) {
        let app = self.clone();
        slint::Timer::single_shot(std::time::Duration::from_millis(1), move || {
            if handle(app.window.window()).is_some() {
                app.install_frame();
                then(&app);
            } else {
                app.when_ready(then);
            }
        });
    }
}
