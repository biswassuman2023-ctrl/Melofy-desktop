//! The window's Rust side: one object that hears callbacks, reads snapshots and sets properties.
//!
//! It lives on the interface thread. The methods are spread over the modules by subject.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::mpsc::Sender;

use melofy_api::{AlbumId, Command, Library, Player, PlayerSnapshot, QueueSnapshot, SongId};
use slint::{ComponentHandle, Timer};

use crate::clock::Clock;
use crate::collection::CollectionState;
use crate::covers::CoverState;
use crate::lyrics::LyricState;
use crate::menus::MenuState;
use crate::options::Options;
use crate::worker::{self, Done, Job};
use crate::{AppWindow, CompactWindow, Ui};

pub struct App {
    pub window: AppWindow,
    pub compact: RefCell<Option<CompactWindow>>,
    pub player: Arc<dyn Player>,
    pub library: Arc<dyn Library>,
    pub options: Options,
    pub reduced: Cell<bool>,
    pub jobs: Sender<Job>,
    pub snapshot: RefCell<Arc<PlayerSnapshot>>,
    pub queue: RefCell<Arc<QueueSnapshot>>,
    pub covers: RefCell<CoverState>,
    pub lyrics: RefCell<LyricState>,
    pub collection: RefCell<CollectionState>,
    pub menus: RefCell<MenuState>,
    pub timers: Timers,
    pub notice_seen: Cell<u64>,
    /// Version of the library that the lists show.
    pub library_seen: Cell<u64>,
    /// The folder window is open.
    pub choosing: Cell<bool>,
    pub clock: RefCell<Option<Clock>>,
    /// What `hidden` said last. Asking walks through the open windows, too slow for each picture.
    pub was_hidden: Cell<bool>,
    #[cfg(windows)]
    pub frame: RefCell<Option<melofy_platform::frame::Frame>>,
}

/// All timers are single shots that are set again only while something is due.
#[derive(Default)]
pub struct Timers {
    pub progress: Timer,
    pub lyrics: Timer,
    pub atmosphere: Timer,
    pub notice: Timer,
    pub slide: Timer,
    pub morph: Timer,
    pub panel: Timer,
    pub glide: Timer,
    pub cover_size: Timer,
}

thread_local! {
    /// Lets other threads reach the window through the event loop.
    static CURRENT: RefCell<Weak<App>> = const { RefCell::new(Weak::new()) };
}

/// Runs `action` on the interface thread, if the window still exists.
pub fn post(action: impl FnOnce(&Rc<App>) + Send + 'static) {
    // An error means that the event loop has ended, and nobody is left to be told.
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(app) = CURRENT.with_borrow(Weak::upgrade) {
            action(&app);
        }
    });
}

impl App {
    pub fn create(
        window: AppWindow,
        player: Arc<dyn Player>,
        library: Arc<dyn Library>,
        options: Options,
        reduced: bool,
    ) -> std::io::Result<Rc<Self>> {
        let jobs = worker::start(library.clone(), |done| post(move |app| app.delivered(done)))?;
        let app = Rc::new(Self {
            snapshot: RefCell::new(player.player()),
            queue: RefCell::new(player.queue()),
            window,
            compact: RefCell::default(),
            player,
            library,
            options,
            reduced: Cell::new(reduced),
            jobs,
            covers: RefCell::default(),
            lyrics: RefCell::default(),
            collection: RefCell::default(),
            menus: RefCell::default(),
            timers: Timers::default(),
            notice_seen: Cell::new(0),
            library_seen: Cell::new(0),
            choosing: Cell::new(false),
            clock: RefCell::default(),
            was_hidden: Cell::new(false),
            #[cfg(windows)]
            frame: RefCell::default(),
        });
        CURRENT.set(Rc::downgrade(&app));
        app.wire();
        Ok(app)
    }

    pub fn ui(&self) -> Ui<'_> {
        self.window.global::<Ui>()
    }

    /// Both windows show the same player.
    pub fn each_ui(&self, set: impl Fn(&Ui)) {
        set(&self.ui());
        if let Some(compact) = &*self.compact.borrow() {
            set(&compact.global::<Ui>());
        }
    }

    pub fn send(&self, command: Command) {
        self.player.send(command);
    }

    pub fn work(&self, job: Job) {
        // The worker ends only together with this object.
        let _ = self.jobs.send(job);
    }

    fn delivered(self: &Rc<Self>, done: Done) {
        match done {
            Done::Cover { album, use_for, picture } => self.cover_arrived(album, use_for, picture),
            Done::Lyrics(song, lyrics) => self.lyrics_arrived(song, lyrics),
            Done::List { serial, ids } => self.list_arrived(serial, ids),
        }
    }

    pub fn playing_song(&self) -> Option<SongId> {
        self.snapshot.borrow().song.as_ref().map(|song| song.id)
    }

    pub fn playing_album(&self) -> Option<AlbumId> {
        self.snapshot.borrow().song.as_ref().map(|song| song.album)
    }

    /// True if drawing would be wasted. Asked only when something wants to move.
    pub fn hidden(&self) -> bool {
        #[cfg(windows)]
        {
            let window = match &*self.compact.borrow() {
                Some(compact) => crate::window::handle(compact.window()),
                None => crate::window::handle(self.window.window()),
            };
            window.is_some_and(melofy_platform::window::is_covered_or_minimised)
        }
        #[cfg(not(windows))]
        self.window.window().is_minimized()
    }

    /// Connects every callback of the window.
    fn wire(self: &Rc<Self>) {
        let ui = self.ui();
        self.wire_player(&ui);
        self.wire_stage(&ui);
        self.wire_lyrics(&ui);
        self.wire_collection(&ui);
        self.wire_menus(&ui);
        self.wire_keys(&ui);
        self.wire_frame(&ui);
    }

    /// A callback that does not keep the window alive.
    pub fn on<T: Default + 'static, A: 'static>(
        self: &Rc<Self>,
        run: impl Fn(&Rc<App>, A) -> T + 'static,
    ) -> impl Fn(A) -> T + 'static {
        let app = Rc::downgrade(self);
        move |argument| app.upgrade().map(|app| run(&app, argument)).unwrap_or_default()
    }
}
