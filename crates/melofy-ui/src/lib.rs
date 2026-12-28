//! The window of Melofy Desktop: Stage, Collection, lyrics and the compact window.
//!
//! It knows only `melofy-api` and `melofy-platform`. It sends commands, reads snapshots and
//! asks the library for the rows that can be seen.

mod app;
mod atmosphere;
mod bridge;
mod clock;
mod collection;
mod covers;
mod driver;
mod geometry;
mod keys;
mod lyrics;
mod menus;
mod music;
mod options;
mod panel;
mod rail;
mod rows;
mod text;
mod timeline;
mod window;
mod worker;

use std::sync::Arc;

use melofy_api::{Library, Player};
use slint::{BackendSelector, ComponentHandle};

pub use options::{Options, Renderer, Scene, TestOptions};

mod generated {
    #![allow(clippy::all)]
    slint::include_modules!();
}
use generated::*;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Opens the window and returns when it is closed. Must be called on the main thread.
pub fn run(player: Arc<dyn Player>, library: Arc<dyn Library>, options: Options) -> Result<()> {
    let passive = options.test.passive;
    BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name(match options.renderer {
            Renderer::FemtoVg => "femtovg".into(),
            Renderer::Software => "software".into(),
        })
        .with_winit_window_attributes_hook(move |attributes| attributes.with_active(!passive))
        .select()?;

    let window = AppWindow::new()?;
    let reduced = options.reduced_motion.unwrap_or_else(system_reduced_motion);
    let size = driver::start_size(&options);
    window.window().set_size(slint::LogicalSize::new(size.0, size.1));

    let app = app::App::create(window, player, library, options, reduced)?;
    app.set_reduced(reduced);
    app.go(collection::Page::Albums);
    app.follow_player();
    app.follow_library();
    app.window.show()?;
    app.when_ready(driver::start);
    slint::run_event_loop()?;
    Ok(())
}

fn system_reduced_motion() -> bool {
    #[cfg(windows)]
    return melofy_platform::system::reduced_motion();
    #[cfg(not(windows))]
    false
}
