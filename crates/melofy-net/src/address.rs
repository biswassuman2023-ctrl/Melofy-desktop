use std::fmt;
use std::time::Instant;

/// Where to send a request. Any part may be secret.
#[derive(Clone)]
pub struct Address {
    pub url: String,
    pub headers: Vec<(String, String)>,
    /// After this moment the address is renewed before it is used.
    pub expires: Option<Instant>,
}

impl Address {
    pub fn new(url: impl Into<String>) -> Self {
        Self { url: url.into(), headers: Vec::new(), expires: None }
    }
}

impl fmt::Debug for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Address(..)")
    }
}
