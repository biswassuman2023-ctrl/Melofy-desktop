//! The window's Rust side: one object that hears callbacks, reads snapshots and sets properties.
//!
//! It lives on the interface thread. The methods are spread over the modules by subject.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use melofy_api::{
    AlbumId, BANDS, Command, Extras, Library, LibraryStatus, OutputDevice, Player, PlayerSnapshot, Preferences,
    QueueSnapshot, Settings, SongId, Updates,
};
use slint::{ComponentHandle, Timer, VecModel};

use crate::art::ArtState;
use crate::clock::Clock;
use crate::collection::CollectionState;
use crate::covers::CoverState;
use crate::lyrics::LyricState;
use crate::menus::MenuState;
use crate::options::Options;
use crate::search::SearchState;
use crate::side::SideState;
use crate::worker::{Done, Job, Workers};
use crate::{AppWindow, CompactWindow, SettingLine, Ui};

pub struct App {
    pub window: AppWindow,
    pub compact: RefCell<Option<CompactWindow>>,
    pub player: Arc<dyn Player>,
    pub library: Arc<dyn Library>,
    pub preferences: Arc<dyn Preferences>,
    /// Discord, Last.fm and listening together, where this Melofy has them.
    pub extras: Option<Arc<dyn Extras>>,
    pub updates: Option<Arc<dyn Updates>>,
    /// The version of the last message about an update.
    pub update_told: RefCell<String>,
    /// The last message of a room that was shown.
    pub news_seen: Cell<u64>,
    /// The settings as they are now.
    pub settings: RefCell<Settings>,
    pub setting_model: Rc<VecModel<SettingLine>>,
    /// For pictures: a state of the library that the generated one does not have.
    pub shown_status: RefCell<Option<LibraryStatus>>,
    pub options: Options,
    pub reduced: Cell<bool>,
    /// A row had the focus when the full player opened.
    pub list_before_full: Cell<bool>,
    pub jobs: Workers,
    pub snapshot: RefCell<Arc<PlayerSnapshot>>,
    pub queue: RefCell<Arc<QueueSnapshot>>,
    pub covers: RefCell<CoverState>,
    pub lyrics: RefCell<LyricState>,
    pub collection: RefCell<CollectionState>,
    pub menus: RefCell<MenuState>,
    pub search: RefCell<SearchState>,
    pub art: RefCell<ArtState>,
    pub side: RefCell<SideState>,
    /// What the button beside the message takes back.
    pub undo: RefCell<Option<Undo>>,
    pub timers: Timers,
    pub notice_seen: Cell<u64>,
    /// Version of the library that the lists show.
    pub library_seen: Cell<u64>,
    /// The folder window is open.
    pub choosing: Cell<bool>,
    pub clock: RefCell<Option<Clock>>,
    /// What `hidden` said last. Asking walks through the open windows, too slow for each picture.
    pub was_hidden: Cell<bool>,
    /// While words run, the progress line waits for their next picture instead of asking for its own.
    pub progress_due: Cell<bool>,
    /// Where the sound can go; asked when the settings open.
    pub outputs: RefCell<Vec<OutputDevice>>,
    /// Heights of the equaliser's sliders. One model for all time: a new one would build new sliders,
    /// and the one under the mouse would be gone.
    pub bands: Rc<VecModel<f32>>,
    /// The group of settings that is open.
    pub setting_group: Cell<usize>,
    /// What stands in the fields of the settings.
    pub typed: RefCell<std::collections::HashMap<String, String>>,
    /// The song that was told last to those who want to know what is heard.
    pub heard: Cell<Option<melofy_api::SongId>>,
    #[cfg(windows)]
    pub frame: RefCell<Option<melofy_platform::frame::Frame>>,
    #[cfg(windows)]
    pub desk: RefCell<crate::desk::DeskState>,
}

pub enum Undo {
    Recent(Vec<String>),
    History,
    Playlist,
    /// Not a way back, but a way forward: installs the new version.
    Update,
    Queue,
    Folder(PathBuf),
}

/// All timers are single shots that are set again only while something is due.
#[derive(Default)]
pub struct Timers {
    pub progress: Timer,
    pub lyrics: Timer,
    pub looking: Timer,
    pub clock: Timer,
    pub art: Timer,
    pub art_sides: Timer,
    pub backdrop: Timer,
    pub notice: Timer,
    pub slide: Timer,
    pub morph: Timer,
    pub panel: Timer,
    pub glide: Timer,
    pub cover_size: Timer,
    pub online: Timer,
    pub mini: Timer,
    pub updates: Timer,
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
        preferences: Arc<dyn Preferences>,
        more: crate::More,
        options: Options,
    ) -> std::io::Result<Rc<Self>> {
        let jobs = Workers::start(&library, |done| post(move |app| app.delivered(done)))?;
        let app = Rc::new(Self {
            snapshot: RefCell::new(player.player()),
            queue: RefCell::new(player.queue()),
            window,
            compact: RefCell::default(),
            player,
            art: RefCell::new(ArtState::start(&library)?),
            side: RefCell::default(),
            library,
            settings: RefCell::new(preferences.get()),
            preferences,
            extras: more.extras,
            updates: more.updates,
            update_told: RefCell::default(),
            news_seen: Cell::default(),
            setting_model: Rc::default(),
            shown_status: RefCell::default(),
            options,
            reduced: Cell::new(false),
            list_before_full: Cell::new(false),
            jobs,
            covers: RefCell::default(),
            lyrics: RefCell::default(),
            collection: RefCell::default(),
            menus: RefCell::default(),
            search: RefCell::default(),
            undo: RefCell::default(),
            timers: Timers::default(),
            notice_seen: Cell::new(0),
            library_seen: Cell::new(0),
            choosing: Cell::new(false),
            clock: RefCell::default(),
            was_hidden: Cell::new(false),
            progress_due: Cell::new(false),
            outputs: RefCell::default(),
            bands: Rc::new(VecModel::from(vec![0.5; BANDS])),
            typed: RefCell::default(),
            heard: Cell::default(),
            setting_group: Cell::new(0),
            #[cfg(windows)]
            frame: RefCell::default(),
            #[cfg(windows)]
            desk: RefCell::default(),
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
        self.jobs.send(job);
    }

    fn delivered(self: &Rc<Self>, done: Done) {
        match done {
            Done::Song { album, small, backdrop } => self.song_cover_arrived(album, small, backdrop),
            Done::Cover { art, use_for, picture } => self.cover_arrived(art, use_for, picture),
            Done::Card(album, file) => self.card_arrived(album, &file),
            Done::Lyrics(song, lyrics) => self.lyrics_arrived(song, lyrics),
            Done::List { serial, ids } => self.list_arrived(serial, ids),
            Done::Found { serial, query, found } => self.found(serial, &query, &found),
        }
    }

    pub fn status(&self) -> Option<LibraryStatus> {
        self.shown_status.borrow().clone().or_else(|| self.library.status())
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
        self.wire_side(&ui);
        self.wire_search(&ui);
        self.wire_settings(&ui);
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
