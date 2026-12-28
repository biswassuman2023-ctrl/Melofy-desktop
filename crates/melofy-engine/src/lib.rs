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
mod loudness;
mod output;
mod padding;
mod render;
mod resample;
mod source;
mod stretch;
mod tone;

pub use engine::{Between, Clock, Config, Engine, Event, OpenSource, Sound, State, Track, Warning};
pub use output::{
    CpalOutput, Device, MakeRenderer, MemoryOutput, MemoryProbe, OnLost, OutputBackend, OutputError, OutputStream,
    devices,
};
pub use render::{Renderer, STEREO};
pub use source::{Cancel, FileSource, Loudness, Reason, Source};
pub use stretch::{FASTEST, SLOWEST};
pub use tone::{BANDS, CENTRES, RANGE};
