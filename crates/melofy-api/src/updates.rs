//! New versions of Melofy.

use crate::Problem;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UpdateStage {
    /// Nobody has looked yet.
    #[default]
    Unknown,
    Looking,
    /// There is nothing newer.
    Newest,
    Found,
    /// Per cent that have arrived.
    Loading(u8),
    /// The installer runs and will end this Melofy.
    Installing,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdateState {
    pub stage: UpdateStage,
    /// Of the newer Melofy.
    pub version: String,
    /// What is new in it, in one sentence.
    pub notes: String,
    /// Why the last step did not work.
    pub problem: Option<Problem>,
    /// False for a copy that no installer has put in its place. It cannot renew itself.
    pub installed: bool,
}

/// Nothing here waits for anybody, and nothing is asked before the first call.
pub trait Updates: Send + Sync {
    fn state(&self) -> UpdateState;
    fn look(&self);
    /// Loads the version that was found, checks it and starts its installer.
    fn install(&self);
    /// Where a person finds the newest version.
    fn page(&self) -> String;
    /// Called from another thread after the state has changed. Must return quickly.
    fn on_change(&self, notify: Box<dyn Fn() + Send + Sync>);
}
