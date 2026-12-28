//! The window prototype: generated library, real session, real engine.
//!
//!     melofy-window [--songs FOLDER] [--volume 0-100] [--play] [switches of the window]

// Without this, Windows opens a console behind the window. Test runs keep their output, because
// they are started from a console and redirect it.
#![windows_subsystem = "windows"]

use std::path::PathBuf;
use std::sync::Arc;

use melofy_api::{AlbumId, Command, Library, Player, Sort};
use melofy_core::{Session, SettingsService};
use melofy_demo::DemoLibrary;
use melofy_engine::CpalOutput;

const HELP: &str = "\
  --songs FOLDER           where the eight generated songs are, or are written to
  --volume 0-100           60 by default
  --play                   start playing at once";

struct Start {
    songs: PathBuf,
    volume: f32,
    play: bool,
}

fn start_options(rest: Vec<String>) -> Result<Start, String> {
    let beside = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join("songs")));
    let mut start = Start { songs: beside.unwrap_or_else(|| "songs".into()), volume: 0.6, play: false };
    let mut rest = rest.into_iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--songs" => start.songs = rest.next().ok_or("--songs needs a folder")?.into(),
            "--volume" => {
                let percent = rest.next().and_then(|v| v.parse::<u8>().ok()).ok_or("--volume needs 0 to 100")?;
                start.volume = f32::from(percent.min(100)) / 100.0;
            }
            "--play" => start.play = true,
            other => return Err(format!("unknown switch {other}\n{HELP}\n{}", melofy_ui::Options::HELP)),
        }
    }
    Ok(start)
}

fn main() -> melofy_ui::Result<()> {
    // The component sheet instead of the window: --sheet PAGE [--appearance light] [--size WxH] [--snapshot FILE]
    if std::env::args().any(|arg| arg == "--sheet") {
        return melofy_ui::run_sheet(
            Arc::new(DemoLibrary::new(None)),
            melofy_ui::SheetOptions::from_args(std::env::args().skip(1))?,
        );
    }
    let (options, rest) = melofy_ui::Options::from_args(std::env::args().skip(1))?;
    let start = start_options(rest)?;

    // Needs some seconds once. The library notices finished files by itself.
    let folder = start.songs.clone();
    std::thread::spawn(move || {
        if let Err(error) = melofy_demo::write_songs(&folder) {
            eprintln!("the songs could not be written: {error}");
        }
    });

    let library: Arc<dyn Library> = Arc::new(DemoLibrary::new(Some(&start.songs)));
    let session = Arc::new(Session::new(library.clone(), Box::new(CpalOutput::default()))?);
    session.send(Command::SetVolume(start.volume));
    // Begin with a song on the Stage: the second album has audio, and its songs flow into each
    // other. Paused, unless asked otherwise; the pause arrives long before the first sample.
    let album = library.albums("", Sort::RecentlyAdded).get(1).copied().unwrap_or(AlbumId(1));
    if !matches!(options.scene, Some(melofy_ui::Scene::Empty)) {
        session.send(Command::PlayAlbum { album, from: None });
        if !start.play {
            session.send(Command::Pause);
        }
    }
    melofy_ui::run(session, library, Arc::new(SettingsService::temporary()), options)
}
