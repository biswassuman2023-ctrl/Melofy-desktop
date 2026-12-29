//! Discord, Last.fm, playlists from Spotify and listening together, as the settings show them.

use std::rc::Rc;

use melofy_api::{AccountStage, DiscordState, LibraryCommand, Problem, Settings, TogetherStage};

use slint::ComponentHandle;

use crate::SettingLine;
use crate::account::{Lines, action, field, switch};
use crate::app::{App, post};

const DISCORD: &str = "https://discord.com/developers/applications";
const LAST_FM: &str = "https://www.last.fm/api/account/create";
const SPOTIFY: &str = "https://www.spotify.com/account/privacy/";
/// Songs that were not found and are shown one by one.
const MISSING: usize = 30;

fn heading(title: &str) -> SettingLine {
    SettingLine { title: title.into(), ..SettingLine::default() }
}

/// A field that shows what is stored.
fn stored(id: &str, title: &str, note: &str, hint: &str, text: &str) -> SettingLine {
    SettingLine { note: note.into(), value_text: text.into(), ..field(id, title, hint, false) }
}

impl App {
    pub fn follow_extras(self: &Rc<Self>) {
        let Some(extras) = &self.extras else { return };
        extras.configure(&self.settings.borrow());
        extras.on_change(Box::new(|| {
            post(|app| {
                app.show_settings();
                let Some(extras) = &app.extras else { return };
                let (number, news) = extras.together().news;
                if app.news_seen.replace(number) != number && !news.is_empty() {
                    app.say(news);
                }
            });
        }));
    }

    pub fn extras_lines(&self, s: &Settings, lines: &mut Lines) {
        if let Some(extras) = &self.extras {
            lines.push((heading("Together"), ""));
            self.together_lines(s, &extras.together(), lines);
            lines.push((heading("Connections"), ""));
            self.discord_lines(s, extras.discord(), lines);
            self.last_fm_lines(lines);
        } else if self.library.online().is_some() {
            lines.push((heading("Connections"), ""));
        }
        self.spotify_lines(lines);
    }

    fn together_lines(&self, s: &Settings, state: &melofy_api::TogetherState, lines: &mut Lines) {
        let words = "listen together jam room friends party invitation";
        let people = |title: &str| SettingLine {
            kind: 9,
            id: "people".into(),
            title: title.into(),
            note: state.people.join(", ").into(),
            ..SettingLine::default()
        };
        match state.stage {
            TogetherStage::Alone => {
                let name = stored("together name", "Your name", "The others see it.", "Your name", &s.together_name);
                lines.push((name, words));
                let note = match state.problem {
                    Some(Problem::NotFound) => "The room is over.",
                    Some(Problem::Offline) => "The meeting place was not reached.",
                    Some(Problem::NotPermitted) => "The room is full.",
                    Some(Problem::Unsupported) => "This is not an invitation, or the server is not one of Melofy.",
                    Some(_) => "That did not work. Try again.",
                    None => "The others hear what you play, at the same moment. You get an invitation to send.",
                };
                lines.push((action("together start", "Start a room", note, "Start"), words));
                lines.push((field("invitation", "Or join one", "Paste the invitation", false), words));
                lines.push((action("together join", "", "Your music follows the host.", "Join"), words));
                let note = "Without one, you meet in your home network.";
                let server =
                    stored("together server", "Server for the internet", note, "https://…", &s.together_server);
                lines.push((server, words));
            }
            TogetherStage::Connecting => {
                lines.push((action("together leave", "One moment", "", "Cancel"), words));
            }
            TogetherStage::Host => {
                lines.push((action("invite", "Invitation", &state.invitation, "Copy"), words));
                lines.push((people("In your room"), words));
                let note = "The music of the others goes on alone.";
                lines.push((action("together leave", "End the room", note, "End"), words));
            }
            TogetherStage::Guest => {
                lines.push((people("You listen together"), words));
                let note = "Songs you add to the queue go to the host.";
                lines.push((action("together leave", "Leave the room", note, "Leave"), words));
            }
        }
    }

    fn discord_lines(&self, s: &Settings, state: DiscordState, lines: &mut Lines) {
        let words = "discord rich presence status friends";
        let note = match (s.discord, state) {
            (true, DiscordState::Connected) => "Connected. Your friends see the song.",
            (true, DiscordState::WrongId) => "Discord does not know this application ID.",
            (true, DiscordState::Waiting) => "Waits for Discord on this computer.",
            (true, DiscordState::Off) => "Needs the application ID below.",
            (false, _) => "Title, artist and cover of the song go to Discord.",
        };
        lines.push((switch("discord", "Show the song in Discord", note, s.discord), words));
        if s.discord {
            let note = "A number that Discord gives you for free.";
            let id = stored("discord id", "Application ID", note, "123456789012345678", &s.discord_application);
            lines.push((id, words));
            let note = "Make a new application there and call it Melofy.";
            lines.push((action("discord page", "Get an application ID", note, "Open Discord"), words));
        }
    }

    fn last_fm_lines(&self, lines: &mut Lines) {
        let words = "last.fm lastfm scrobble scrobbling";
        let Some(extras) = &self.extras else { return };
        let state = extras.last_fm().account_state();
        match state.stage {
            AccountStage::NoKey => {
                let note = "Last.fm wants every program to have a key. You make it once, for free.";
                lines.push((action("last.fm page", "Last.fm: make a key", note, "Open Last.fm"), words));
                lines.push((field("last.fm key", "Paste the API key", "API key", false), words));
                lines.push((field("last.fm secret", "Paste the shared secret", "Shared secret", true), words));
                let note = match state.problem {
                    Some(_) => "This is not a key. Each of the two has 32 signs.",
                    None => "The key stays in the Credential Manager of Windows.",
                };
                lines.push((action("last.fm save", "Save the key", note, "Save"), words));
            }
            AccountStage::SignedOut => {
                let note = match state.problem {
                    None => "Last.fm writes down what you hear, after half of each song.",
                    Some(Problem::Offline) => "Last.fm was not reached. Look at your connection, then try again.",
                    Some(_) => "Last.fm did not accept this. Look at the key, then try again.",
                };
                lines.push((action("last.fm in", "Last.fm", note, "Connect"), words));
                lines.push((action("last.fm forget", "Key of Melofy at Last.fm", "Saved.", "Remove"), words));
            }
            AccountStage::Waiting => {
                let note = "Allow it in your browser, then come back.";
                lines.push((action("last.fm cancel", "Last.fm", note, "Cancel"), words));
            }
            AccountStage::SignedIn => {
                let note = format!("Connected as {}.", state.name);
                lines.push((action("last.fm out", "Last.fm", &note, "Disconnect"), words));
            }
        }
    }

    fn spotify_lines(&self, lines: &mut Lines) {
        let Some(online) = self.library.online() else { return };
        let words = "spotify transfer import playlists liked csv exportify";
        let state = online.transfer();
        let note = "Ask Spotify for a copy of your account data. It comes by mail after some days.";
        lines.push((action("spotify page", "Playlists from Spotify", note, "Open Spotify"), words));
        let note = match state.problem {
            Some(Problem::NotFound) => "No playlists are in that folder. Unpack the file from Spotify first.",
            _ => "The unpacked files, or tables from Exportify.",
        };
        lines.push((action("spotify folder", "Choose the folder with your lists", note, "Choose"), words));
        let done = state.total - state.left;
        if state.running {
            let note = format!("{done} of {} songs. You can go on listening.", state.total);
            lines.push((action("spotify stop", "Looking for your songs", &note, "Stop"), words));
        } else if state.left > 0 {
            let why = match state.problem {
                Some(Problem::Offline) => " The internet was not reached.",
                Some(Problem::Busy) => " YouTube Music wants a break.",
                _ => "",
            };
            let note = format!("{} songs are left.{why}", state.left);
            lines.push((action("spotify go", "Look for the rest", &note, "Go on"), words));
        }
        if state.missing_count > 0 {
            let title = format!("Not found: {}", state.missing_count);
            lines.push((action("spotify drop", &title, "You can look for them yourself.", "Forget"), words));
            for (number, (title, artist)) in state.missing.iter().take(MISSING).enumerate() {
                lines.push((action(&format!("missing {number}"), title, artist, "Search"), words));
            }
        }
    }

    /// True if the button belongs to one of these.
    pub fn extras_act(self: &Rc<Self>, id: &str) -> bool {
        if let Some(number) = id.strip_prefix("missing ").and_then(|number| number.parse::<usize>().ok()) {
            let state = self.library.online().map(|online| online.transfer()).unwrap_or_default();
            if let Some((title, artist)) = state.missing.get(number) {
                self.search_for(&format!("{title} {artist}"));
            }
            return true;
        }
        match id {
            "spotify page" => self.browse(SPOTIFY),
            "spotify folder" => self.choose_lists(),
            "spotify stop" => self.library.manage(LibraryCommand::KeepLooking(false)),
            "spotify go" => self.library.manage(LibraryCommand::KeepLooking(true)),
            "spotify drop" => self.library.manage(LibraryCommand::DropMissing),
            _ => return self.company_act(id),
        }
        self.show_settings();
        true
    }

    fn company_act(self: &Rc<Self>, id: &str) -> bool {
        let Some(extras) = &self.extras else { return false };
        let (last_fm, settings) = (extras.last_fm(), self.settings.borrow().clone());
        match id {
            "discord page" => self.browse(DISCORD),
            "last.fm page" => self.browse(LAST_FM),
            "last.fm save" => {
                last_fm.set_key(&self.typed("last.fm key"), &self.typed("last.fm secret"));
                if last_fm.account_state().stage != AccountStage::NoKey {
                    self.typed.borrow_mut().clear();
                }
            }
            "last.fm in" => last_fm.sign_in(),
            "last.fm cancel" => last_fm.cancel(),
            "last.fm out" => last_fm.sign_out(),
            "last.fm forget" => last_fm.set_key("", ""),
            "together start" => extras.start_together(&settings.together_server, &settings.together_name),
            "together join" => extras.join_together(&self.typed("invitation"), &settings.together_name),
            "together leave" => extras.leave_together(),
            "invite" =>
            {
                #[cfg(windows)]
                if melofy_platform::system::copy(&extras.together().invitation) {
                    self.say("The invitation is copied. Paste it to your friends.");
                }
            }
            "people" => {}
            _ => return false,
        }
        self.show_settings();
        true
    }

    /// Where the unpacked files from Spotify are.
    fn choose_lists(self: &Rc<Self>) {
        #[cfg(windows)]
        {
            if self.choosing.replace(true) {
                return;
            }
            let owner = crate::window::handle(self.window.window());
            let ask = std::thread::Builder::new().name("melofy-dialog".into()).spawn(move || {
                let folder = melofy_platform::dialog::pick_folder(owner, "Choose the folder from Spotify");
                post(move |app| {
                    app.choosing.set(false);
                    if let Some(folder) = folder {
                        app.library.manage(LibraryCommand::Transfer(folder));
                        app.show_settings();
                    }
                });
            });
            if ask.is_err() {
                self.choosing.set(false);
            }
        }
    }
}
