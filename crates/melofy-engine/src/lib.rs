//! Melofy's audio engine: turns readable sources into sound.
//!
//! ```text
//! deck worker ─┐
//!              ├─ control thread: join, resample ── ring ── renderer (device callback)
//! deck worker ─┘
//! ```
//!
//! * A **deck** ([`deck`]) opens and decodes one song on its own thread. A stuck source can only
//!   block its own deck.
//! * The **control thread** ([`control`]) owns every decision. It joins decks, converts the rate and
//!   fills the ring.
//! * The **renderer** ([`render`]) is the whole body of the device callback: copy, gain, short
//!   fades. It never allocates, locks or waits.
//!
//! The engine knows nothing about interfaces, networks or providers.

mod control;
mod deck;
mod decode;
mod engine;
mod output;
mod padding;
mod render;
mod resample;
mod source;

pub use engine::{Clock, Config, Engine, Event, OpenSource, State, Track, Warning};
pub use output::{
    CpalOutput, MakeRenderer, MemoryOutput, MemoryProbe, OnLost, OutputBackend, OutputError, OutputStream,
};
pub use render::{Renderer, STEREO};
pub use source::{Cancel, FileSource, Reason, Source};
