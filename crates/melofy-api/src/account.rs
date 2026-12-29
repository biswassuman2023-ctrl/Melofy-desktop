//! The user's account at the online service, and small secrets such as its keys.

use crate::Problem;

/// Keeps a few short texts that nobody else may read. On Windows this is the Credential Manager.
pub trait Vault: Send + Sync {
    fn read(&self, name: &str) -> Option<String>;
    /// False if it could not be kept.
    fn write(&self, name: &str, value: &str) -> bool;
    fn forget(&self, name: &str);
}

/// Forgets everything when the program ends. For tests, and where there is no other vault.
#[derive(Default)]
pub struct MemoryVault(std::sync::Mutex<std::collections::HashMap<String, String>>);

impl MemoryVault {
    fn all(&self) -> std::sync::MutexGuard<'_, std::collections::HashMap<String, String>> {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl Vault for MemoryVault {
    fn read(&self, name: &str) -> Option<String> {
        self.all().get(name).cloned()
    }

    fn write(&self, name: &str, value: &str) -> bool {
        self.all().insert(name.into(), value.into());
        true
    }

    fn forget(&self, name: &str) {
        self.all().remove(name);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AccountStage {
    /// The service wants programs to have a key, and this Melofy has none.
    #[default]
    NoKey,
    SignedOut,
    /// The browser is open, and the user decides there.
    Waiting,
    SignedIn,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccountState {
    pub stage: AccountStage,
    /// Of the user, as the service shows it. Empty if it does not say.
    pub name: String,
    /// Why the last sign-in did not work.
    pub problem: Option<Problem>,
}

/// Nothing here waits. [`crate::Library::on_change`] tells when the state has changed.
pub trait Account: Send + Sync {
    fn account_state(&self) -> AccountState;
    /// The key of this Melofy at the service. Empty texts remove it, and sign out as well.
    fn set_key(&self, id: &str, secret: &str);
    /// Opens the page of the service in the user's own browser.
    fn sign_in(&self);
    fn cancel(&self);
    /// Forgets the permission here and gives it back to the service.
    fn sign_out(&self);
}
