//! Loads lists in the background.

use std::io;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use melofy_api::{AccountStage, AccountState, Library, ListState, PlaylistId, Problem};
use melofy_provider_api::{Page, Provider, ProviderError};
use melofy_providers::YouTubeMusic;
use melofy_providers::youtube::account::GoogleAccount;

use crate::history::History;
use crate::known::{Content, Known, OWN, Rows};
use crate::problem;
use crate::saved::Saved;

/// A search while a long playlist is still being read must not wait for it.
const THREADS: usize = 4;
/// Songs of one page, as many as the service sends at a time.
const PAGE: usize = 100;
/// Shelves of the front page. It goes on almost without end.
const SHELVES: usize = 30;
/// The front page changes during the day.
const FRESH: Duration = Duration::from_secs(60 * 60);

pub struct Shared {
    pub music: YouTubeMusic,
    pub local: Arc<dyn Library>,
    pub google: GoogleAccount,
    pub history: History,
    pub saved: Saved,
    account: Mutex<AccountState>,
    pub listeners: Mutex<Vec<Arc<dyn Fn() + Send + Sync>>>,
    known: Mutex<Known>,
    version: AtomicU64,
    /// The last song was cut off, so a pause is not about too many questions.
    pub withheld: AtomicBool,
    /// Lists to load.
    orders: Mutex<Sender<PlaylistId>>,
}

impl Shared {
    pub fn start(
        local: Arc<dyn Library>,
        music: YouTubeMusic,
        google: GoogleAccount,
        history: History,
        saved: Saved,
    ) -> io::Result<Arc<Self>> {
        let (orders, waiting) = channel();
        let shared = Arc::new(Self {
            music,
            local,
            account: Mutex::new(look(&google, None)),
            google,
            history,
            saved,
            listeners: Mutex::default(),
            known: Mutex::default(),
            version: AtomicU64::new(0),
            withheld: AtomicBool::new(false),
            orders: Mutex::new(orders),
        });
        let waiting = Arc::new(Mutex::new(waiting));
        for _ in 0..THREADS {
            // The threads end when nobody else holds the library any more.
            let (shared, waiting) = (Arc::downgrade(&shared), waiting.clone());
            std::thread::Builder::new().name("melofy-online".into()).spawn(move || work(&shared, &waiting))?;
        }
        Ok(shared)
    }

    pub fn known(&self) -> MutexGuard<'_, Known> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn account(&self) -> AccountState {
        self.account.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn set_account(&self, state: AccountState) {
        let old = std::mem::replace(&mut *self.account.lock().unwrap_or_else(PoisonError::into_inner), state.clone());
        if old != state {
            self.changed();
        }
    }

    /// Asks the vault again.
    pub fn look_at_account(&self, problem: Option<Problem>) {
        self.set_account(look(&self.google, problem));
    }

    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Acquire)
    }

    /// What is known of a list, and an order for the rest if nobody has asked before.
    pub fn wanted(&self, id: PlaylistId) -> Rows {
        let mut known = self.known();
        let old = match known.loaded(id) {
            None => true,
            Some((ListState::Ready, Some(read))) => read.elapsed() > FRESH && known.content(id) == Some(Content::Home),
            Some(_) => false,
        };
        if old {
            self.order(&mut known, id);
        }
        known.rows(id)
    }

    pub fn reload(&self, id: PlaylistId) {
        let mut known = self.known();
        if !matches!(known.loaded(id), Some((ListState::Loading, _))) {
            self.order(&mut known, id);
        }
    }

    fn order(&self, known: &mut Known, id: PlaylistId) {
        known.set_state(id, ListState::Loading);
        // Fails only if the threads are gone, and then nobody waits any more.
        let _ = self.orders.lock().unwrap_or_else(PoisonError::into_inner).send(id);
    }

    pub fn changed(&self) {
        self.version.fetch_add(1, Ordering::AcqRel);
        // Not called under the lock: a listener may ask for the library.
        let listeners = self.listeners.lock().unwrap_or_else(PoisonError::into_inner).clone();
        listeners.iter().for_each(|notify| notify());
    }
}

fn look(google: &GoogleAccount, problem: Option<Problem>) -> AccountState {
    let stage = match (google.has_key(), google.is_signed_in()) {
        (false, _) => AccountStage::NoKey,
        (_, false) => AccountStage::SignedOut,
        _ => AccountStage::SignedIn,
    };
    AccountState { stage, name: google.name(), problem }
}

fn work(shared: &Weak<Shared>, waiting: &Mutex<Receiver<PlaylistId>>) {
    loop {
        let next = waiting.lock().unwrap_or_else(PoisonError::into_inner).recv();
        let (Ok(id), Some(shared)) = (next, shared.upgrade()) else { return };
        load(&shared, id);
    }
}

fn load(shared: &Shared, id: PlaylistId) {
    let Some(content) = shared.known().content(id) else { return };
    if let Content::Suggestions(text) = &content {
        let suggested = shared.music.suggest(text);
        let mut known = shared.known();
        let state = match suggested {
            Ok(suggested) => {
                known.add_suggestions(id, suggested);
                ListState::Ready
            }
            Err(error) => ListState::Failed(problem(error)),
        };
        known.set_state(id, state);
        drop(known);
        return shared.changed();
    }
    let names = match content {
        Content::History => Some(shared.history.names()),
        Content::Saved(number) => Some(shared.saved.songs(number)),
        _ => None,
    };
    if let Some(names) = names {
        let find = |name: &String| {
            if name.contains('\t') { shared.known().song_named(name) } else { shared.local.song_named(name) }
        };
        let songs = names.iter().filter_map(find).collect();
        let mut known = shared.known();
        known.set_songs(id, songs);
        known.set_state(id, ListState::Ready);
        drop(known);
        return shared.changed();
    }
    let mut from = Some(0);
    while let Some(offset) = from {
        let page = page(shared, &content, offset);
        if page == Err(ProviderError::NeedsSignIn) && !shared.google.is_signed_in() {
            // Google has ended the permission, or the user has taken it back there.
            shared.look_at_account(Some(Problem::NeedsSignIn));
        }
        {
            let mut known = shared.known();
            let state = match page {
                Ok(page) => {
                    from = page.next.filter(|next| *next > offset);
                    known.add_page(id, page, offset == 0);
                    if from.is_some() { ListState::Loading } else { ListState::Ready }
                }
                // The front page itself is there; what goes with it can be missing.
                Err(_) if content == Content::Home && offset > 0 => {
                    from = None;
                    ListState::Ready
                }
                Err(error) => {
                    from = None;
                    ListState::Failed(problem(error))
                }
            };
            known.set_state(id, state);
        }
        shared.changed();
    }
}

fn page(shared: &Shared, content: &Content, offset: usize) -> Result<Page, ProviderError> {
    let music = &shared.music;
    match content {
        Content::Liked => shared.google.liked(offset),
        Content::Mine => shared.google.playlists(offset),
        Content::History | Content::Saved(_) => Ok(Page::default()),
        Content::Item(item) if item.as_str().starts_with(OWN) => {
            shared.google.songs(&item.as_str()[OWN.len()..], offset)
        }
        // Its parts are counted, not their shelves.
        Content::Home => {
            let part = offset.checked_sub(1).and_then(|at| YouTubeMusic::front_pages().nth(at));
            let next = (offset < YouTubeMusic::front_pages().count()).then_some(offset + 1);
            Ok(Page { next, ..music.list(part.as_ref(), 0, SHELVES)? })
        }
        Content::Search(text, filter) => music.find(text, *filter, PAGE).map(|items| Page { items, next: None }),
        // Words, not items: `load` asks for them itself.
        Content::Suggestions(_) => Ok(Page { items: Vec::new(), next: None }),
        Content::Item(item) => music.list(Some(item), offset, PAGE),
    }
}
