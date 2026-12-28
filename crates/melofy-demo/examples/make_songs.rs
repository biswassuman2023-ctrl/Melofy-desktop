//! Writes the audible songs of the demo library.
//!
//! `cargo run --release -p melofy-demo --example make_songs -- <folder>`

use std::path::PathBuf;
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = PathBuf::from(std::env::args_os().nth(1).ok_or("give a folder")?);
    let start = Instant::now();
    let files = melofy_demo::write_songs(&folder)?;
    let mut bytes = 0;
    for file in &files {
        bytes += file.metadata()?.len();
        println!("{}", file.display());
    }
    println!("{} files, {:.1} MB, {:.1} s", files.len(), bytes as f64 / 1e6, start.elapsed().as_secs_f32());
    Ok(())
}
