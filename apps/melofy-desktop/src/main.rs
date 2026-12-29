//! Melofy Desktop: YouTube Music and the music on this computer, in the window of Melofy.
//!
//!     melofy [--data FOLDER] [--folder FOLDER] [--volume 0-100] [--play] [switches of the window]

// Without this, Windows opens a console behind the window. Test runs keep their output, because
// they are started from a console and redirect it.
#![windows_subsystem = "windows"]

use std::path::PathBuf;
use std::sync::Arc;

use melofy_api::{Command, Library, LibraryCommand, Player, Preferences, Settings, Sort, Vault};
use melofy_core::{Session, SettingsService};
use melofy_engine::{Config, CpalOutput};
use melofy_extras::{Company, Outside};
use melofy_library::LocalLibrary;
use melofy_net::HttpClient;
use melofy_online::OnlineLibrary;
use melofy_ui::More;
use melofy_update::Updater;

const HELP: &str = "\
  --data FOLDER            where Melofy keeps its library, instead of the user's own
  --folder FOLDER          add this music folder
  --volume 0-100           instead of the last one
  --play                   start with the newest album
  --updates ADDRESS        where new versions lie, for tests; they need the same signature";

#[derive(Default)]
struct Start {
    data: Option<PathBuf>,
    folder: Option<PathBuf>,
    volume: Option<f32>,
    play: bool,
    updates: Option<String>,
}

fn start_options(rest: Vec<String>) -> Result<Start, String> {
    let mut start = Start::default();
    let mut rest = rest.into_iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--data" => start.data = Some(rest.next().ok_or("--data needs a folder")?.into()),
            "--folder" => start.folder = Some(rest.next().ok_or("--folder needs a folder")?.into()),
            "--volume" => {
                let percent = rest.next().and_then(|v| v.parse::<u8>().ok()).ok_or("--volume needs 0 to 100")?;
                start.volume = Some(f32::from(percent.min(100)) / 100.0);
            }
            "--play" => start.play = true,
            "--updates" => start.updates = Some(rest.next().ok_or("--updates needs an address")?),
            other => return Err(format!("unknown switch {other}\n{HELP}\n{}", melofy_ui::Options::HELP)),
        }
    }
    Ok(start)
}

/// Not the roaming folder: a database must not be synchronised by copying its file.
fn data_folder() -> Result<PathBuf, String> {
    let local = std::env::var_os("LOCALAPPDATA").ok_or("Windows does not say where programs keep their data")?;
    Ok(PathBuf::from(local).join("Melofy"))
}

/// Each data folder has its own entries in the Credential Manager.
struct WindowsVault(String);

impl Vault for WindowsVault {
    fn read(&self, name: &str) -> Option<String> {
        melofy_platform::vault::read(&self.0, name)
    }

    fn write(&self, name: &str, value: &str) -> bool {
        melofy_platform::vault::write(&self.0, name, value)
    }

    fn forget(&self, name: &str) {
        melofy_platform::vault::forget(&self.0, name);
    }
}

fn run() -> melofy_ui::Result<()> {
    let (mut options, rest) = melofy_ui::Options::from_args(std::env::args().skip(1))?;
    let start = start_options(rest)?;
    let folder = start.data.map_or_else(data_folder, Ok)?;
    let key = melofy_platform::presence::key(&folder);
    let Some(_alone) = melofy_platform::presence::alone(&key) else { return Ok(()) };
    options.key = Some(key.clone());
    let installed = melofy_platform::installed::is_this();
    if installed {
        melofy_platform::installed::use_name();
    }
    let library = Arc::new(LocalLibrary::open(&folder)?);
    if let Some(music) = start.folder {
        library.manage(LibraryCommand::AddFolder(music));
    }
    let lists: Arc<dyn Library> = library.clone();
    let vault: Arc<dyn Vault> = Arc::new(WindowsVault(key.clone()));
    let client = HttpClient::new();
    let browser = Arc::new(melofy_platform::system::open_page);
    let online = OnlineLibrary::new(lists, client.clone(), vault.clone(), folder.clone(), browser.clone())?;
    let online = Arc::new(online);
    let resolve = online.resolve();
    let lists: Arc<dyn Library> = online;
    let output = Box::new(CpalOutput::default());
    // The volume follows from the settings below, before anything plays.
    let session = Arc::new(Session::with(lists.clone(), resolve, output, Config::default(), 0.0)?);
    let settings = Arc::new(SettingsService::new(library.clone()));
    let last = settings.get();
    let usual = if last.keep_volume { last.volume } else { last.start_volume };
    lists.manage(LibraryCommand::HideExplicit(last.hide_explicit));
    lists.manage(LibraryCommand::OnlineLyrics(last.online_lyrics));
    lists.manage(LibraryCommand::KeepHistory(last.keep_history));
    session.send(Command::Configure(Box::new(last)));
    session.send(Command::SetVolume(start.volume.unwrap_or(usual)));
    session.remember(library.clone());
    if start.play
        && let Some(album) = library.albums("", Sort::RecentlyAdded).first()
    {
        session.send(Command::PlayAlbum { album: *album, from: None });
    }
    let waiting = Some(folder.join("last-fm.json"));
    let updates = Updater::new(client.clone(), &folder, start.updates, installed);
    let company = Company::new(session.clone(), lists.clone(), client, vault, waiting, browser, Outside::default());
    let more = More { extras: Some(Arc::new(company)), updates: Some(Arc::new(updates)) };
    melofy_ui::run(session.clone(), lists, settings.clone(), more, options)?;
    // A volume for one start only is not remembered.
    if start.volume.is_none() {
        settings.set(Settings { volume: session.player().volume, ..settings.get() });
    }
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        melofy_platform::dialog::warn("Melofy cannot start", &error.to_string());
        std::process::exit(1);
    }
}
