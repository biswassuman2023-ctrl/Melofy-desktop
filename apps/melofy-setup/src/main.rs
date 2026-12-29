//! Installs Melofy, or renews it. The same program without its files removes it.
//!
//!     melofy-setup [--quiet | --update] [--folder FOLDER] [--data FOLDER]
//!     uninstall    [--quiet] [--folder FOLDER] [--data FOLDER] [--forget]

#![windows_subsystem = "windows"]

use std::path::{Path, PathBuf};
use std::process::Command;

use melofy_setup::pack::{self, Pack};
use melofy_setup::{Places, install, place, remove};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Shell::{FOLDERID_Desktop, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
use windows::Win32::UI::WindowsAndMessaging::{IDCANCEL, IDOK};
use windows::core::{BOOL, HSTRING, PCWSTR};

#[derive(Default)]
struct Start {
    /// Says nothing at all.
    quiet: bool,
    /// Called by Melofy: opens it again afterwards.
    update: bool,
    forget: bool,
    folder: Option<PathBuf>,
    data: Option<PathBuf>,
}

fn start() -> Result<Start, String> {
    let mut start = Start::default();
    let mut rest = std::env::args_os().skip(1);
    while let Some(word) = rest.next() {
        let mut folder = || rest.next().map(PathBuf::from).ok_or("A folder is missing.");
        match word.to_str() {
            Some("--quiet") => start.quiet = true,
            Some("--update") => start.update = true,
            Some("--forget") => start.forget = true,
            Some("--folder") => start.folder = Some(folder()?),
            Some("--data") => start.data = Some(folder()?),
            _ => return Err(format!("{} is not a switch of this program.", word.display())),
        }
    }
    Ok(start)
}

/// A dialog of Windows with one or two buttons. Returns whether the first was pressed, and the tick.
fn ask(title: &str, text: &str, button: &str, other: Option<&str>, tick: Option<(&str, bool)>) -> (bool, bool) {
    let wide = |text: &str| HSTRING::from(text);
    let (caption, title, text, button) = (wide("Melofy"), wide(title), wide(text), wide(button));
    let (other, words) = (other.map(wide), tick.map(|(words, _)| wide(words)));
    let mut buttons = vec![TASKDIALOG_BUTTON { nButtonID: IDOK.0, pszButtonText: PCWSTR(button.as_ptr()) }];
    if let Some(other) = &other {
        buttons.push(TASKDIALOG_BUTTON { nButtonID: IDCANCEL.0, pszButtonText: PCWSTR(other.as_ptr()) });
    }
    let mut flags = TDF_ALLOW_DIALOG_CANCELLATION | TDF_SIZE_TO_CONTENT;
    if tick.is_some_and(|(_, on)| on) {
        flags |= TDF_VERIFICATION_FLAG_CHECKED;
    }
    let mut config = TASKDIALOGCONFIG {
        cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
        dwFlags: flags,
        pszWindowTitle: PCWSTR(caption.as_ptr()),
        pszMainInstruction: PCWSTR(title.as_ptr()),
        pszContent: PCWSTR(text.as_ptr()),
        cButtons: buttons.len() as u32,
        pButtons: buttons.as_ptr(),
        nDefaultButton: IDOK.0,
        ..Default::default()
    };
    // SAFETY: the program itself, whose icon has the number 1 (build.rs).
    config.hInstance = unsafe { GetModuleHandleW(None) }.unwrap_or_default().into();
    config.Anonymous1.pszMainIcon = PCWSTR(std::ptr::without_provenance(1));
    if let Some(words) = &words {
        config.pszVerificationText = PCWSTR(words.as_ptr());
    }
    let (mut pressed, mut ticked) = (0, BOOL(0));
    // SAFETY: everything that the structure points to lives until the dialog is closed.
    let shown = unsafe { TaskDialogIndirect(&config, Some(&mut pressed), None, Some(&mut ticked)) };
    (shown.is_ok() && pressed == IDOK.0, ticked.as_bool())
}

fn desktop() -> Option<PathBuf> {
    // SAFETY: Windows allocates the text, which is copied and given back.
    unsafe {
        let text = SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None).ok()?;
        let folder = text.to_string().ok().map(PathBuf::from);
        windows::Win32::System::Com::CoTaskMemFree(Some(text.0.cast()));
        folder
    }
}

fn open(program: &Path) {
    let _ = Command::new(program).current_dir(program.parent().unwrap_or(program)).spawn();
}

fn set_up(start: &Start, pack: &Pack, places: &Places) -> Result<(), String> {
    if start.update {
        // Whatever happened, the user gets a Melofy back: the new one or the old one.
        let done = install(pack, places, None);
        let again = Command::new(places.melofy()).arg("--data").arg(&places.data).spawn();
        return done.and(again.map(drop).map_err(|error| format!("Melofy could not be opened. {error}")));
    }
    if start.quiet {
        return install(pack, places, None);
    }
    let there = places.melofy().is_file();
    let megabytes = pack.files.iter().map(|(_, bytes)| bytes.len()).sum::<usize>() / 1_000_000;
    let (title, button) = if there { ("Update Melofy to", "Update") } else { ("Install Melofy", "Install") };
    let text = format!(
        "Only for you, without an administrator. {megabytes} MB in\n{}{}",
        places.program.display(),
        if there { "\n\nYour library and your settings stay." } else { "" }
    );
    let tick = (!there).then_some(("Shortcut on the desktop", true));
    let (go, tick) = ask(&format!("{title} {}", pack.version), &text, button, Some("Cancel"), tick);
    if !go {
        return Ok(());
    }
    install(pack, places, desktop().filter(|_| tick).as_deref())?;
    if ask("Melofy is ready", "You find it in the Start menu.", "Open Melofy", Some("Close"), None).0 {
        open(&places.melofy());
    }
    Ok(())
}

fn take_away(start: &Start, places: &Places) -> Result<(), String> {
    if !places.program.join(place::REMOVER).is_file() {
        return Err("Melofy is not installed here.".into());
    }
    let mut forget = start.forget;
    if !start.quiet {
        let text = "Your music files stay in any case.";
        let tick = Some(("Also delete my library, settings, playlists and sign-ins", false));
        let go;
        (go, forget) = ask("Remove Melofy?", text, "Remove", Some("Cancel"), tick);
        if !go {
            return Ok(());
        }
    }
    // A running program cannot be deleted, but it can be moved. Windows empties this folder itself.
    let own = std::env::current_exe().map_err(|error| error.to_string())?;
    if own.parent().and_then(|folder| folder.canonicalize().ok()) == places.program.canonicalize().ok() {
        let away = std::env::temp_dir().join(format!("melofy-uninstall-{}.exe", std::process::id()));
        std::fs::rename(&own, &away)
            .or_else(|_| {
                // Another disk: the file stays under a name that the next installation cleans up.
                std::fs::rename(&own, own.with_extension("exe.old"))
            })
            .map_err(|error| format!("Melofy could not be removed. {error}"))?;
    }
    remove(places, desktop().as_deref(), forget)?;
    if !start.quiet {
        ask("Melofy is removed", "", "Close", None, None);
    }
    Ok(())
}

fn run(start: &Start) -> Result<(), String> {
    let own = std::env::current_exe().map_err(|error| error.to_string())?;
    let pack = pack::read(&own)?;
    // An installer that was not loaded to its end carries nothing either, but must not remove Melofy.
    let remover = own.file_name().is_some_and(|name| name.eq_ignore_ascii_case(place::REMOVER));
    if pack.is_none() && !remover {
        return Err("The installer is damaged. Load it again.".into());
    }
    let folder = start.folder.clone().or_else(|| {
        // The remover lies beside what it removes.
        let beside = own.parent().filter(|_| pack.is_none())?;
        beside.join(place::PROGRAM).is_file().then(|| beside.into())
    });
    let places = Places::find(folder, start.data.clone())?;
    match &pack {
        Some(pack) => set_up(start, pack, &places),
        None => take_away(start, &places),
    }
}

fn main() {
    let start = start();
    let quiet = start.as_ref().is_ok_and(|start| start.quiet);
    if let Err(problem) = start.and_then(|start| run(&start)) {
        if quiet {
            eprintln!("{problem}");
        } else {
            ask("This did not work", &problem, "Close", None, None);
        }
        std::process::exit(1);
    }
}
