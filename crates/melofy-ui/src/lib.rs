//! The window of Melofy Desktop: Stage, Collection, lyrics and the compact window.
//!
//! It knows only `melofy-api` and `melofy-platform`. It sends commands, reads snapshots and
//! asks the library for the rows that can be seen.

mod app;
mod atmosphere;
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
mod sheet;
mod text;
mod tiles;
mod timeline;
mod visits;
mod walk;
mod window;
mod worker;

use std::sync::Arc;

use melofy_api::{Library, Player, Preferences};
use slint::{BackendSelector, ComponentHandle};

pub use options::{Options, Renderer, Scene, TestOptions};
pub use sheet::{SheetOptions, run_sheet};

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
    app.settings_changed();
    app.load_list(true);
    app.follow_player();
    app.follow_library();
    app.window.show()?;
    app.follow_window();
    app.when_ready(driver::start);
    slint::run_event_loop()?;
    Ok(())
}

/// `passive`: the window does not take the focus.
fn choose_renderer(renderer: Renderer, passive: bool) -> Result<()> {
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
