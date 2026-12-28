//! Session and queue: Melofy without a window.

mod media;
mod queue;
mod session;

pub use media::opener;
pub use queue::Queue;
pub use session::{Resolve, Session, gain};
