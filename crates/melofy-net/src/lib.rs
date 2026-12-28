//! HTTP for all providers: one client with limits, and songs that are read in ranges.
//!
//! TLS checks cannot be turned off, and plain HTTP works only inside the home network. Errors and
//! debug output never contain addresses or headers, because both may hold secrets.

mod address;
mod client;
mod error;
mod guard;
mod song;
mod source;

pub use address::Address;
pub use client::{Answer, HttpClient};
pub use error::NetError;
pub use source::{Cancelled, HttpSource, Renew, SourceOptions};
