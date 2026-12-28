//! The built-in providers. They share the contract and a text filter, and nothing else.

pub mod local;
pub mod opensubsonic;
mod reason;
pub mod youtube;

pub use local::LocalFolder;
pub use opensubsonic::{Auth, OpenSubsonic, Secret, ServerConfig};
pub use youtube::YouTubeMusic;
