//! What Melofy does with others: Discord, Last.fm, and listening together.

use crate::{Account, Problem, Settings, SongId};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DiscordState {
    #[default]
    Off,
    /// Discord does not run, or nothing has played yet.
    Waiting,
    Connected,
    /// Discord does not know this application ID.
    WrongId,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TogetherStage {
    #[default]
    Alone,
    Connecting,
    /// The others hear what plays here.
    Host,
    /// This Melofy plays what the host plays.
    Guest,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TogetherState {
    pub stage: TogetherStage,
    /// What the others paste to come in.
    pub invitation: String,
    /// Everybody in the room, the host first.
    pub people: Vec<String>,
    /// Why it did not work or has ended.
    pub problem: Option<Problem>,
    /// Something to tell the user. A new number means a new message.
    pub news: (u64, String),
}

/// Nothing here waits for anybody. Nothing runs and nothing is sent before the user wants it.
pub trait Extras: Send + Sync {
    /// The settings have changed.
    fn configure(&self, settings: &Settings);
    fn discord(&self) -> DiscordState;
    fn last_fm(&self) -> &dyn Account;
    fn together(&self) -> TogetherState;
    /// Opens a room, on this computer for the home network or, with an address, on that server.
    fn start_together(&self, server: &str, name: &str);
    fn join_together(&self, invitation: &str, name: &str);
    fn leave_together(&self);
    /// A guest's songs go to the queue of the host. False if this is not a guest.
    fn ask_host(&self, songs: &[SongId]) -> bool;
    /// Called from another thread after a state has changed. Must return quickly.
    fn on_change(&self, notify: Box<dyn Fn() + Send + Sync>);
}
