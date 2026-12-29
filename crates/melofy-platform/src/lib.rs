//! Windows adapters of Melofy: installed fonts, the window frame and system state.
//!
//! The library does not depend on the interface framework. Windows are passed as
//! `isize` handles, so that callers need neither this crate's `windows` version nor Slint's.

pub mod dialog;
pub mod display;

#[cfg(windows)]
pub mod autostart;
#[cfg(windows)]
pub mod frame;
#[cfg(windows)]
pub mod installed;
#[cfg(windows)]
pub mod presence;
#[cfg(windows)]
pub mod signature;
#[cfg(windows)]
pub mod system;
#[cfg(windows)]
pub mod vault;
#[cfg(windows)]
pub mod window;
