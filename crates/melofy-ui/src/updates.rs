//! New versions of Melofy, in the settings and as a message.

use std::rc::Rc;
use std::time::Duration;

use melofy_api::{Problem, Settings, UpdateStage};
use slint::TimerMode;

use crate::account::{Lines, action, switch};
use crate::app::{App, Undo, post};

/// After the start: first the window and the music, then this.
pub const SOON: Duration = Duration::from_secs(30);
const AGAIN: Duration = Duration::from_secs(24 * 60 * 60);

impl App {
    pub fn follow_updates(self: &Rc<Self>) {
        let Some(updates) = &self.updates else { return };
        updates.on_change(Box::new(|| {
            post(|app| {
                app.show_settings();
                app.tell_update();
            });
        }));
        self.plan_updates(SOON);
    }

    /// Looks after this time and then once a day, if the user wants it.
    pub fn plan_updates(self: &Rc<Self>, after: Duration) {
        self.timers.updates.stop();
        // Pictures and tests ask nobody.
        if !self.settings.borrow().look_for_updates || self.options.key.is_none() {
            return;
        }
        let look = self.on(|app, ()| {
            if let Some(updates) = &app.updates {
                updates.look();
            }
            app.plan_updates(AGAIN);
        });
        self.timers.updates.start(TimerMode::SingleShot, after, move || look(()));
    }

    /// Says once that there is a new version.
    fn tell_update(self: &Rc<Self>) {
        let Some(state) = self.updates.as_ref().map(|updates| updates.state()) else { return };
        if state.stage != UpdateStage::Found || state.problem.is_some() || *self.update_told.borrow() == state.version {
            return;
        }
        let text = format!("Melofy {} is here.", state.version);
        self.update_told.replace(state.version);
        self.say_undo(text, Undo::Update);
    }

    pub fn install_update(self: &Rc<Self>) {
        let Some(updates) = &self.updates else { return };
        if updates.state().installed {
            self.say("Melofy loads the update and opens again.");
            updates.install();
        } else {
            self.browse(&updates.page());
        }
    }

    pub fn update_lines(&self, s: &Settings, lines: &mut Lines) {
        let Some(updates) = &self.updates else { return };
        let words = "update updates new version upgrade";
        let state = updates.state();
        let (title, note, button) = match state.stage {
            UpdateStage::Found => {
                let note = match state.problem {
                    None if state.installed => state.notes.clone(),
                    None => "This copy was not installed, so load the installer from the page.".into(),
                    Some(Problem::Offline) => "The connection broke. Nothing has changed.".into(),
                    Some(Problem::NotPermitted) => "The file is not the right one, so it was deleted.".into(),
                    Some(_) => "That did not work. Nothing has changed.".into(),
                };
                let title = format!("Melofy {} is here", state.version);
                (title, note, if state.installed { "Update" } else { "Open page" })
            }
            UpdateStage::Loading(percent) => ("Updating Melofy".into(), format!("{percent} % loaded."), ""),
            UpdateStage::Installing => ("Updating Melofy".into(), "Melofy closes and opens again.".into(), ""),
            UpdateStage::Looking => ("Updates".into(), "One moment.".into(), ""),
            UpdateStage::Newest => ("Updates".into(), "You have the newest version.".into(), "Look again"),
            UpdateStage::Unknown => {
                let note = match state.problem {
                    None => format!("You have version {}.", env!("CARGO_PKG_VERSION")),
                    Some(Problem::Offline) => "The internet was not reached.".into(),
                    Some(Problem::NotPermitted) => {
                        "What was found does not come from Melofy, so it was ignored.".into()
                    }
                    Some(_) => "That did not work. Try again later.".into(),
                };
                ("Updates".into(), note, "Look now")
            }
        };
        let id = if state.stage == UpdateStage::Found { "update go" } else { "update look" };
        if button.is_empty() {
            let line = crate::SettingLine { kind: 9, ..action(id, &title, &note, "") };
            lines.push((line, words));
        } else {
            lines.push((action(id, &title, &note, button), words));
        }
        let note = "Asks GitHub once a day. Nothing about you is sent.";
        lines.push((switch("look for updates", "Look for updates", note, s.look_for_updates), words));
    }

    /// True if the button belongs to the updates.
    pub fn update_act(self: &Rc<Self>, id: &str) -> bool {
        let Some(updates) = &self.updates else { return false };
        match id {
            "update look" => updates.look(),
            "update go" => self.install_update(),
            _ => return false,
        }
        self.show_settings();
        true
    }
}
