//! Developer tool: makes the test audio of the engine and checks it. Never part of the player.
//!
//! `melofy-lab media <folder>` writes the files, `melofy-lab check <folder>` decodes them again.

mod cases;
mod check;
mod damaged;
mod decode;
mod flac;
mod m4a;
mod manifest;
mod mp3;
mod mp4;
mod opus_file;
mod pcm;
mod signal;
mod vorbis;
mod wav;

use manifest::Manifest;
use std::path::Path;
use std::process::ExitCode;

pub type Res<T> = Result<T, Box<dyn std::error::Error>>;

/// Writes a file in one step, so that a test running meanwhile never sees half of it, and leaves
/// it alone if nothing changed.
pub fn put(path: &Path, bytes: &[u8]) -> Res<()> {
    if std::fs::read(path).is_ok_and(|old| old == bytes) {
        return Ok(());
    }
    let mut half = path.as_os_str().to_owned();
    half.push(".part");
    std::fs::write(&half, bytes)?;
    Ok(std::fs::rename(&half, path)?)
}

fn media(folder: &Path) -> Res<()> {
    std::fs::create_dir_all(folder)?;
    let mut manifest = Manifest {
        about: "Made by `melofy-lab media`: an original generated signal, encoded by the programs named below. \
                `<case>-whole.f32` is the exact PCM as raw little-endian f32, always interleaved stereo \
                (mono on both sides), at the rate of the case."
            .to_owned(),
        cut_frame: signal::CUT,
        ..Manifest::default()
    };
    for case in &cases::CASES {
        cases::make(folder, case, &mut manifest).map_err(|e| format!("{}: {e}", case.name))?;
        println!("{} written", case.name);
    }
    manifest.save(folder)?;
    m4a::make(folder, &mut manifest)?;
    damaged::make(folder, &mut manifest)?;
    manifest.save(folder)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["media", folder] => media(Path::new(folder)).map(|()| true),
        ["check", folder] => check::run(Path::new(folder)),
        _ => Err("usage: melofy-lab media <out folder> | melofy-lab check <folder>".into()),
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("melofy-lab: {e}");
            ExitCode::from(2)
        }
    }
}
