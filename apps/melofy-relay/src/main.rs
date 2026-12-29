//! The meeting place for listening together over the internet. It passes on what is playing and
//! where; it never sees any music. Put it behind a web server that speaks https.
//!
//!     melofy-relay [ADDRESS]        for example 127.0.0.1:47600, which is also the default

use melofy_extras::relay::Relay;

fn main() {
    let address = std::env::args().nth(1).unwrap_or_else(|| "127.0.0.1:47600".into());
    match Relay::start(&address) {
        Ok(relay) => {
            println!("Melofy relay at {}", relay.address());
            loop {
                std::thread::park();
            }
        }
        Err(error) => {
            eprintln!("{address}: {error}");
            std::process::exit(1);
        }
    }
}
