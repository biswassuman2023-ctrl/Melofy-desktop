//! What Melofy does with others: Discord, Last.fm, and listening together. Without the user's wish
//! there is no thread and no connection.

mod discord;
mod last_fm;
pub mod relay;
mod together;
mod watch;

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use melofy_api::*;
use melofy_net::HttpClient;

pub use discord::{Open, Pipe, open_pipe};
use last_fm::LastFm;
pub use last_fm::Places;
use together::Together;
use watch::Watch;

type Listeners = Arc<Mutex<Vec<Box<dyn Fn() + Send + Sync>>>>;
/// Shows a page to the user. False if there is no way to.
pub type Browser = Arc<dyn Fn(&str) -> bool + Send + Sync>;

pub struct Company {
    watch: Arc<Watch>,
    together: Arc<Together>,
    browser: Browser,
    listeners: Listeners,
    /// While the browser is open, and the last problem.
    signing: Arc<Mutex<(bool, Option<Problem>)>>,
    discord: Mutex<Option<String>>,
}

/// Where the others are. Tests have their own.
pub struct Outside {
    pub last_fm: Places,
    pub discord: Box<dyn Fn() -> Open + Send + Sync>,
}

impl Default for Outside {
    fn default() -> Self {
        Self { last_fm: Places::default(), discord: Box::new(|| Box::new(open_pipe)) }
    }
}

impl Company {
    pub fn new(
        player: Arc<dyn Player>,
        library: Arc<dyn Library>,
        client: HttpClient,
        vault: Arc<dyn Vault>,
        waiting: Option<PathBuf>,
        browser: Browser,
        outside: Outside,
    ) -> Self {
        let listeners = Listeners::default();
        let tell = || {
            let listeners = listeners.clone();
            Box::new(move || {
                listeners.lock().unwrap_or_else(PoisonError::into_inner).iter().for_each(|notify| notify());
            })
        };
        let last_fm = LastFm::new(client.clone(), vault, outside.last_fm, waiting);
        let watch = Arc::new(Watch::new(player.clone(), library.clone(), last_fm, outside.discord, tell()));
        let together = Arc::new(Together::new(player.clone(), library, client, tell()));
        let (one, two) = (Arc::downgrade(&watch), Arc::downgrade(&together));
        player.on_change(Box::new(move || {
            if let (Some(watch), Some(together)) = (one.upgrade(), two.upgrade()) {
                watch.changed();
                together.changed();
            }
        }));
        Self { watch, together, browser, listeners, signing: Arc::default(), discord: Mutex::default() }
    }

    fn look_again(&self) {
        let discord = self.discord.lock().unwrap_or_else(PoisonError::into_inner).clone();
        self.watch.configure(discord, self.watch.last_fm.is_signed_in());
    }

    fn tell(&self) {
        self.listeners.lock().unwrap_or_else(PoisonError::into_inner).iter().for_each(|notify| notify());
    }

    fn signing(&self) -> std::sync::MutexGuard<'_, (bool, Option<Problem>)> {
        self.signing.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for Company {
    fn drop(&mut self) {
        self.watch.end();
        if self.together.state().stage != TogetherStage::Alone {
            self.together.leave();
            // So that the others hear at once that the room is over.
            thread::sleep(std::time::Duration::from_millis(150));
        }
    }
}

impl Extras for Company {
    fn configure(&self, settings: &Settings) {
        let id = settings.discord_application.trim();
        let good = (15..=25).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit());
        *self.discord.lock().unwrap_or_else(PoisonError::into_inner) =
            (settings.discord && good).then(|| id.to_owned());
        self.look_again();
    }

    fn discord(&self) -> DiscordState {
        self.watch.state()
    }

    fn last_fm(&self) -> &dyn Account {
        self
    }

    fn together(&self) -> TogetherState {
        self.together.state()
    }

    fn start_together(&self, server: &str, name: &str) {
        self.together.start(server, name);
    }

    fn join_together(&self, invitation: &str, name: &str) {
        self.together.join(invitation, name);
    }

    fn leave_together(&self) {
        self.together.leave();
    }

    fn ask_host(&self, songs: &[SongId]) -> bool {
        self.together.ask(songs)
    }

    fn on_change(&self, notify: Box<dyn Fn() + Send + Sync>) {
        self.listeners.lock().unwrap_or_else(PoisonError::into_inner).push(notify);
    }
}

/// Last.fm.
impl Account for Company {
    fn account_state(&self) -> AccountState {
        let last_fm = &self.watch.last_fm;
        let (waiting, problem) = *self.signing();
        let stage = if !last_fm.has_key() {
            AccountStage::NoKey
        } else if waiting {
            AccountStage::Waiting
        } else if last_fm.is_signed_in() {
            AccountStage::SignedIn
        } else {
            AccountStage::SignedOut
        };
        AccountState { stage, name: last_fm.name(), problem }
    }

    fn set_key(&self, id: &str, secret: &str) {
        let last_fm = &self.watch.last_fm;
        let mut problem = None;
        if id.is_empty() && secret.is_empty() {
            last_fm.forget_key();
        } else if !last_fm.set_key(id, secret) {
            problem = Some(Problem::Unsupported);
        }
        self.signing().1 = problem;
        self.look_again();
        self.tell();
    }

    fn sign_in(&self) {
        if self.account_state().stage != AccountStage::SignedOut {
            return;
        }
        *self.signing() = (true, None);
        let (watch, browser, signing) = (self.watch.clone(), self.browser.clone(), self.signing.clone());
        let listeners = self.listeners.clone();
        let started = thread::Builder::new().name("melofy-account".into()).spawn(move || {
            let done = watch.last_fm.sign_in(&|page| browser(page));
            *signing.lock().unwrap_or_else(PoisonError::into_inner) = (false, done.err());
            if done == Ok(true) {
                let discord = watch.wanted();
                watch.configure(discord, true);
            }
            listeners.lock().unwrap_or_else(PoisonError::into_inner).iter().for_each(|notify| notify());
        });
        if started.is_err() {
            *self.signing() = (false, Some(Problem::Unsupported));
        }
        self.tell();
    }

    fn cancel(&self) {
        self.watch.last_fm.cancel();
    }

    fn sign_out(&self) {
        self.watch.last_fm.sign_out();
        self.signing().1 = None;
        self.look_again();
        self.tell();
    }
}
