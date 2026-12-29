//! Music folders: choosing one, and following the library while it reads them.

use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use melofy_api::{LibraryCommand, LibraryStatus};
use slint::ComponentHandle;

use crate::app::{App, Undo, post};
use crate::collection::Page;
use crate::text;

/// What the Collection says when it has nothing to show: title, hint, and the name of a button.
pub struct Nothing {
    pub title: &'static str,
    pub hint: String,
    pub action: &'static str,
}

pub fn nothing(status: Option<&LibraryStatus>) -> Nothing {
    let say = |title, hint: &str, action| Nothing { title, hint: hint.into(), action };
    let Some(status) = status else {
        return say("Where is your music?", "Your shelf fills as soon as Melofy knows a folder with songs.", "");
    };
    match (&status.folders[..], status.scan) {
        ([], _) => say(
            "Where is your music?",
            "Choose the folder that holds it. Melofy only reads there and changes nothing.",
            "Choose a folder",
        ),
        (_, Some(_)) => say("Reading your music", "Albums appear here one after another.", ""),
        (folders, None) if folders.iter().all(|folder| !folder.available) => {
            say("Your music is away", "Connect the disk that holds it, then look again.", "Look again")
        }
        (folders, None) => Nothing {
            title: "No songs found",
            hint: match folders {
                [folder] => format!("There is no music Melofy can play in {}.", name(&folder.path)),
                _ => "There is no music Melofy can play in your folders.".into(),
            },
            action: "Choose another folder",
        },
    }
}

/// Follows the number of songs while the library is at work.
pub fn progress(status: Option<&LibraryStatus>) -> String {
    match status.and_then(|status| status.scan) {
        Some(scan) if scan.total > 0 => format!(", {} %", u64::from(scan.done) * 100 / u64::from(scan.total)),
        Some(_) => ", looking for changes".into(),
        None => String::new(),
    }
}

pub fn name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |name| name.to_string_lossy().into_owned())
}

impl App {
    pub fn follow_library(self: &Rc<Self>) {
        static WAITING: AtomicBool = AtomicBool::new(false);
        self.library.on_change(Box::new(|| {
            if !WAITING.swap(true, Ordering::AcqRel) {
                post(|app| {
                    WAITING.store(false, Ordering::Release);
                    app.library_changed();
                });
            }
        }));
        self.library_changed();
        let act = self.on(|app, ()| {
            let page = app.collection.borrow().page;
            if app.online_list(page).is_some() {
                return app.load_list(false);
            }
            if page == Page::Playlists {
                return app.open_setting("Account");
            }
            match app.status() {
                Some(status) if !status.folders.is_empty() && status.folders.iter().all(|f| !f.available) => {
                    app.library.manage(LibraryCommand::Rescan)
                }
                _ => app.choose_folder(),
            }
        });
        self.ui().on_empty_act(move || act(()));
    }

    fn library_changed(self: &Rc<Self>) {
        let Some(status) = self.status() else { return };
        if self.library_seen.replace(status.version) == status.version {
            self.describe();
        } else {
            self.art.borrow_mut().look_again();
            self.reload_list();
            self.online_changed();
        }
        self.show_settings();
    }

    /// The window of Windows runs on its own thread, so that music and lyrics go on.
    pub fn choose_folder(self: &Rc<Self>) {
        #[cfg(windows)]
        {
            if self.choosing.replace(true) {
                return;
            }
            let owner = crate::window::handle(self.window.window());
            let ask = std::thread::Builder::new().name("melofy-dialog".into()).spawn(move || {
                let folder = melofy_platform::dialog::pick_folder(owner, "Choose your music folder");
                post(move |app| {
                    app.choosing.set(false);
                    if let Some(folder) = folder {
                        app.say(format!("Melofy reads {}.", name(&folder)));
                        app.library.manage(LibraryCommand::AddFolder(folder));
                    }
                });
            });
            if ask.is_err() {
                self.choosing.set(false);
            }
        }
    }

    pub fn forget_folder(self: &Rc<Self>, number: usize) {
        let folder = self.status().and_then(|status| status.folders.get(number).cloned());
        if let Some(folder) = folder {
            let message = format!("{} left the library. Its files are untouched.", name(&folder.path));
            self.library.manage(LibraryCommand::ForgetFolder(folder.path.clone()));
            self.say_undo(message, Undo::Folder(folder.path));
        }
    }
}

/// "312 songs, 40 %"
pub fn counted(number: usize, one: &str, many: &str, status: Option<&LibraryStatus>) -> String {
    text::count(number, one, many) + &progress(status)
}

#[cfg(test)]
mod tests {
    use super::*;
    use melofy_api::{MusicFolder, ScanProgress};

    #[test]
    fn an_empty_shelf_always_says_why() {
        let folder = |available| MusicFolder { path: "D:\\Music\\Vinyl".into(), available };
        let mut status = LibraryStatus::default();
        assert_eq!(nothing(Some(&status)).action, "Choose a folder");
        status.folders = vec![folder(true)];
        status.scan = Some(ScanProgress { done: 40, total: 160 });
        assert_eq!((nothing(Some(&status)).action, &*progress(Some(&status))), ("", ", 25 %"));
        status.scan = None;
        assert!(nothing(Some(&status)).hint.contains("in Vinyl."));
        status.folders = vec![folder(false)];
        assert_eq!(nothing(Some(&status)).action, "Look again");
    }
}
