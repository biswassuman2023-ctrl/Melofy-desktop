//! The installer of Melofy without its dialogs.

pub mod pack;
pub mod place;

use std::path::{Path, PathBuf};
use std::time::Duration;

use melofy_platform::installed::{self, Value};
use melofy_platform::{autostart, presence, vault};

/// The line that Melofy writes to start with Windows.
const AUTOSTART: &str = "Melofy";
const SHORTCUT: &str = "Melofy.lnk";
/// Saving the queue and the settings takes moments; a blocked program is not worth more.
const PATIENCE: Duration = Duration::from_secs(15);

pub struct Places {
    pub program: PathBuf,
    pub data: PathBuf,
}

fn known(variable: &str) -> Result<PathBuf, String> {
    let folder = std::env::var_os(variable).map(PathBuf::from).filter(|folder| folder.is_absolute());
    folder.ok_or_else(|| format!("Windows does not say where {variable} is."))
}

impl Places {
    /// An installed Melofy stays where it is.
    pub fn find(program: Option<PathBuf>, data: Option<PathBuf>) -> Result<Self, String> {
        let usual = || Ok::<_, String>(known("LOCALAPPDATA")?.join("Programs").join("Melofy"));
        let program = program.or_else(installed::folder).map_or_else(usual, Ok)?;
        let data = data.map_or_else(|| Ok::<_, String>(known("LOCALAPPDATA")?.join("Melofy")), Ok)?;
        Ok(Self { program: std::path::absolute(program).map_err(|e| e.to_string())?, data })
    }

    pub fn melofy(&self) -> PathBuf {
        self.program.join(place::PROGRAM)
    }
}

fn start_menu() -> Result<PathBuf, String> {
    Ok(known("APPDATA")?.join(r"Microsoft\Windows\Start Menu\Programs").join(SHORTCUT))
}

/// Ends a Melofy that uses the data, so that its files can be exchanged and nothing is lost.
pub fn end_melofy(places: &Places) -> Result<(), String> {
    let Some(process) = presence::ask_to_quit(&presence::key(&places.data)) else { return Ok(()) };
    if installed::wait_for(process, PATIENCE) {
        Ok(())
    } else {
        Err("Melofy is still open. Close it, then try again.".into())
    }
}

/// `desktop` is the folder for a second shortcut.
pub fn install(pack: &pack::Pack, places: &Places, desktop: Option<&Path>) -> Result<(), String> {
    let first = !places.melofy().is_file();
    end_melofy(places)?;
    place::put(&places.program, &pack.files).map_err(|error| format!("Melofy could not be written. {error}"))?;
    let refused = |error: windows::core::Error| format!("Windows did not accept an entry. {}", error.message());
    // Who has removed the shortcut does not want it back with every update.
    if first {
        installed::write_shortcut(&start_menu()?, &places.melofy()).map_err(refused)?;
    }
    if let Some(desktop) = desktop {
        installed::write_shortcut(&desktop.join(SHORTCUT), &places.melofy()).map_err(refused)?;
    }
    // Started with Windows from another place until now.
    if autostart::get(AUTOSTART).is_some() {
        autostart::set_program(AUTOSTART, &places.melofy(), "--tray").map_err(refused)?;
    }
    let (icon, remover) = (places.melofy().display().to_string(), places.program.join(place::REMOVER));
    let (remove, quietly) = (format!("\"{}\"", remover.display()), format!("\"{}\" --quiet", remover.display()));
    let size: usize = pack.files.iter().map(|(_, bytes)| bytes.len()).sum();
    let entry = [
        ("DisplayName", Value::Text("Melofy")),
        ("DisplayVersion", Value::Text(&pack.version)),
        ("DisplayIcon", Value::Text(&icon)),
        ("Publisher", Value::Text("Melofy")),
        ("InstallLocation", Value::Text(&places.program.display().to_string())),
        ("UninstallString", Value::Text(&remove)),
        ("QuietUninstallString", Value::Text(&quietly)),
        ("EstimatedSize", Value::Number((size / 1024) as u32)),
        ("NoModify", Value::Number(1)),
        ("NoRepair", Value::Number(1)),
    ];
    installed::write_entry(&entry).map_err(refused)
}

/// `forget` also deletes the library, the settings, the playlists and the stored sign-ins. The music
/// files themselves are never touched.
pub fn remove(places: &Places, desktop: Option<&Path>, forget: bool) -> Result<(), String> {
    end_melofy(places)?;
    place::take(&places.program).map_err(|error| format!("A file could not be deleted. {error}"))?;
    for shortcut in [start_menu().ok(), desktop.map(|desktop| desktop.join(SHORTCUT))].into_iter().flatten() {
        let _ = std::fs::remove_file(shortcut);
    }
    let _ = autostart::set(AUTOSTART, false, "");
    if forget {
        place::forget(&places.data).map_err(|error| format!("The data could not be deleted. {error}"))?;
        vault::forget_all(&presence::key(&places.data));
    }
    installed::remove_entry().map_err(|error| error.message())
}
