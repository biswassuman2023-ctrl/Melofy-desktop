//! The window of Melofy Desktop: menu, lists, player, lyrics and the mini player.
//!
//! It knows only `melofy-api` and `melofy-platform`. It sends commands, reads snapshots and
//! asks the library for the rows that can be seen.

mod app;
mod art;
mod backdrop;
mod bridge;
mod clock;
mod collection;
mod columns;
mod covers;
#[cfg(test)]
mod design;
mod driver;
mod geometry;
mod keys;
mod lyrics;
mod menus;
mod music;
mod options;
mod panel;
mod preferences;
mod rail;
mod rows;
mod search;
mod selection;
mod side;
mod text;
mod timeline;
mod visits;
mod walk;
mod window;
mod worker;

use std::sync::Arc;

use melofy_api::{Library, Player, Preferences};
use slint::{BackendSelector, ComponentHandle};

pub use options::{Options, Renderer, Scene, TestOptions};

mod generated {
    #![allow(clippy::all)]
    slint::include_modules!();
}
use generated::*;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Opens the window and returns when it is closed. Must be called on the main thread.
pub fn run(
    player: Arc<dyn Player>,
    library: Arc<dyn Library>,
    preferences: Arc<dyn Preferences>,
    options: Options,
) -> Result<()> {
    choose_renderer(options.renderer, options.test.passive)?;

    let window = AppWindow::new()?;
    let size = driver::start_size(&options);
    window.window().set_size(slint::LogicalSize::new(size.0, size.1));

    let app = app::App::create(window, player, library, preferences, options)?;
    app.first_backdrop();
    app.settings_changed();
    app.start_page();
    app.load_list(true);
    app.follow_player();
    app.follow_library();
    app.window.show()?;
    app.follow_window();
    app.when_ready(driver::start);
    slint::run_event_loop()?;
    Ok(())
}

/// Up to this many pixels on the screen, the processor alone draws a scrolling window more than 60
/// times per second. Measured: 110 times at 1920×1080 on a laptop of 2020.
const MOST_WITHOUT_CARD: u32 = 2560 * 1600;

/// `passive`: the window does not take the focus.
fn choose_renderer(renderer: Option<Renderer>, passive: bool) -> Result<()> {
    let light = screen_pixels() <= MOST_WITHOUT_CARD;
    let renderer = renderer.unwrap_or(if light { Renderer::Software } else { Renderer::FemtoVg });
    BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name(match renderer {
            Renderer::FemtoVg => "femtovg".into(),
            Renderer::Software => "software".into(),
        })
        .with_winit_window_attributes_hook(move |attributes| attributes.with_active(!passive))
        .select()?;
    Ok(())
}

fn screen_pixels() -> u32 {
    #[cfg(windows)]
    return melofy_platform::system::screen_pixels();
    #[cfg(not(windows))]
    0
}

/// The hour on the clock at the wall.
fn local_hour() -> u16 {
    #[cfg(windows)]
    return melofy_platform::system::local_hour();
    #[cfg(not(windows))]
    12
}

fn system_reduced_motion() -> bool {
    #[cfg(windows)]
    return melofy_platform::system::reduced_motion();
    #[cfg(not(windows))]
    false
}

fn system_light() -> bool {
    #[cfg(windows)]
    return melofy_platform::system::light_apps();
    #[cfg(not(windows))]
    false
}
