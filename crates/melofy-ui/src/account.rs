//! The user's account: how it is shown in the settings, and what its buttons do.

use std::rc::Rc;

use melofy_api::{AccountStage, LibraryCommand, Problem, Settings};
use slint::SharedString;

use crate::SettingLine;
use crate::app::{App, Undo};

pub type Lines = Vec<(SettingLine, &'static str)>;

/// Where Google gives out keys for programs.
const KEYS: &str = "https://console.cloud.google.com/auth/clients";

/// A button at the end of a line.
pub fn action(id: &str, title: &str, note: &str, action: &str) -> SettingLine {
    SettingLine {
        kind: 5,
        id: id.into(),
        title: title.into(),
        note: note.into(),
        action: action.into(),
        ..SettingLine::default()
    }
}

/// A field for one line of text. What is typed goes to `App::typed`. `secret` shows dots.
pub fn field(id: &str, title: &str, hint: &str, secret: bool) -> SettingLine {
    SettingLine {
        kind: 11,
        id: id.into(),
        title: title.into(),
        action: hint.into(),
        on: secret,
        ..SettingLine::default()
    }
}

pub fn switch(id: &str, title: &str, note: &str, on: bool) -> SettingLine {
    SettingLine { kind: 2, id: id.into(), title: title.into(), note: note.into(), on, ..SettingLine::default() }
}

impl App {
    /// What stands in a field of the settings, without spaces at the ends.
    pub fn typed(&self, id: &str) -> String {
        self.typed.borrow().get(id).map(|text| text.trim().to_owned()).unwrap_or_default()
    }

    pub fn account_lines(&self, s: &Settings, lines: &mut Lines) {
        lines.push((SettingLine { title: "Account".into(), ..SettingLine::default() }, ""));
        let words = "google youtube sign in login account likes playlists";
        if let Some(online) = self.library.online() {
            let state = online.account().account_state();
            let name = online.name();
            match state.stage {
                AccountStage::NoKey => {
                    let note = "Google wants every program to have a key. You make it once, for free. Choose the type Desktop app.";
                    lines.push((action("google keys", "1. Make a key at Google", note, "Open Google"), words));
                    lines.push((
                        field("google id", "2. Paste the client ID", "….apps.googleusercontent.com", false),
                        words,
                    ));
                    lines.push((field("google secret", "3. Paste the client secret", "Client secret", true), words));
                    let note = match state.problem {
                        Some(_) => "This is not a key. The client ID ends with .apps.googleusercontent.com.",
                        None => "The key stays in the Credential Manager of Windows.",
                    };
                    lines.push((action("google save", "4. Save the key", note, "Save"), words));
                }
                AccountStage::SignedOut => {
                    let note = state.problem.map_or(
                        "Shows your liked songs and your playlists. Google asks you in your browser, and Melofy may only read.",
                        sign_in_problem,
                    );
                    lines.push((action("google in", name, note, "Sign in"), words));
                    lines.push((action("google forget", "Key of Melofy at Google", "Saved.", "Remove"), words));
                }
                AccountStage::Waiting => {
                    lines.push((action("google cancel", name, "Go on in your browser.", "Cancel"), words));
                }
                AccountStage::SignedIn => {
                    let note = if state.name.is_empty() {
                        "You are signed in.".into()
                    } else {
                        format!("You are signed in as {}.", state.name)
                    };
                    lines.push((action("google out", name, &note, "Sign out"), words));
                }
            }
        }
        let note = "Songs you hear in Melofy. The list stays on this computer.";
        lines.push((switch("history", "Keep a history", note, s.keep_history), "history heard played recent"));
        lines.push((action("clear history", "Clear the history", "", "Clear"), "history delete forget"));
    }

    /// True if the button belongs to the account.
    pub fn account_act(self: &Rc<Self>, id: &str) -> bool {
        if id == "clear history" {
            self.library.manage(LibraryCommand::ClearHistory);
            self.say_undo("Your history is cleared.", Undo::History);
            return true;
        }
        let Some(online) = self.library.online() else { return false };
        let account = online.account();
        match id {
            "google keys" => self.browse(KEYS),
            "google save" => {
                account.set_key(&self.typed("google id"), &self.typed("google secret"));
                if account.account_state().stage != AccountStage::NoKey {
                    self.typed.borrow_mut().clear();
                }
            }
            "google in" => account.sign_in(),
            "google cancel" => account.cancel(),
            "google out" => account.sign_out(),
            "google forget" => account.set_key("", ""),
            _ => return false,
        }
        self.show_settings();
        true
    }

    /// Shows a page in the user's own browser.
    pub fn browse(self: &Rc<Self>, address: &str) {
        #[cfg(windows)]
        if self.options.key.is_none() || !melofy_platform::system::open_page(address) {
            self.say(SharedString::from(format!("Open this page in your browser: {address}")));
        }
    }
}

fn sign_in_problem(problem: Problem) -> &'static str {
    match problem {
        Problem::NeedsSignIn => {
            "Google does not accept this any more. Sign in again; if that does not help, look at the key."
        }
        Problem::NotPermitted => {
            "Google was not told to let Melofy read your playlists. Sign in again and tick the box there."
        }
        Problem::Offline => "Google was not reached. Look at your connection, then try again.",
        Problem::Busy => "Google has no more answers for this key today. Try again tomorrow.",
        _ => "That did not work. Try again.",
    }
}
