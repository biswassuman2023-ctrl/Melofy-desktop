//! Loads lists in the background.

use std::io;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use melofy_api::{ListState, PlaylistId};
use melofy_provider_api::{Page, Provider, ProviderError};
use melofy_providers::YouTubeMusic;

use crate::known::{Content, Known, Rows};
use crate::problem;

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
    pub listeners: Mutex<Vec<Arc<dyn Fn() + Send + Sync>>>,
    known: Mutex<Known>,
    version: AtomicU64,
    /// The last song was cut off, so a pause is not about too many questions.
    pub withheld: AtomicBool,
    /// Lists to load.
    orders: Mutex<Sender<PlaylistId>>,
}

impl Shared {
    pub fn start(music: YouTubeMusic) -> io::Result<Arc<Self>> {
        let (orders, waiting) = channel();
        let shared = Arc::new(Self {
            music,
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
    let mut from = Some(0);
    while let Some(offset) = from {
        let page = page(&shared.music, &content, offset);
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

fn page(music: &YouTubeMusic, content: &Content, offset: usize) -> Result<Page, ProviderError> {
    match content {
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
