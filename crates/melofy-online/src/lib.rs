//! The library of this computer with YouTube Music beside it.
//!
//! The window and the session ask one [`Library`]. Questions about local music go straight through.
//! For online music the answers come from memory ([`known`]); what is missing is loaded by threads
//! of their own ([`load`]), and listeners hear when it is there.

mod history;
mod known;
mod load;
mod lyrics;
mod saved;

use std::io::{self, Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, PoisonError};

use melofy_api::*;
use melofy_core::{Resolve, opener};
use melofy_engine::{Cancel, Loudness, OpenSource, Source, Track};
use melofy_library::picture;
use melofy_net::HttpClient;
use melofy_provider_api::{Item, ItemId, ItemKind, Provider, ProviderError};
use melofy_providers::YouTubeMusic;
use melofy_providers::youtube::Filter;
use melofy_providers::youtube::account::GoogleAccount;

pub use history::History;
use known::Content;
use load::Shared;
pub use lyrics::Lrclib;
use lyrics::Remembered;
pub use saved::Saved;

pub struct OnlineLibrary {
    local: Arc<dyn Library>,
    client: HttpClient,
    shared: Arc<Shared>,
    lrclib: Lrclib,
    lyrics: Remembered,
    browser: Browser,
}

/// Shows a page to the user. False if there is no way to.
pub type Browser = Arc<dyn Fn(&str) -> bool + Send + Sync>;

/// What belongs to the user: the account, what is kept on this computer, and their browser.
pub struct Own {
    pub account: GoogleAccount,
    pub history: History,
    pub saved: Saved,
    pub browser: Browser,
}

impl Own {
    /// Nothing is kept, and nobody can sign in.
    pub fn nothing(client: HttpClient) -> Self {
        Self {
            account: GoogleAccount::new(client, Arc::new(MemoryVault::default())),
            history: History::new(None),
            saved: Saved::new(None),
            browser: Arc::new(|_| false),
        }
    }
}

impl OnlineLibrary {
    /// Does not connect. `folder` is where the history and the playlists of this computer are.
    pub fn new(
        local: Arc<dyn Library>,
        client: HttpClient,
        vault: Arc<dyn Vault>,
        folder: PathBuf,
        browser: Browser,
    ) -> io::Result<Self> {
        let music = YouTubeMusic::new(client.clone());
        let lrclib = Lrclib::new(client.clone());
        let account = GoogleAccount::new(client.clone(), vault);
        let own = Own {
            account,
            history: History::new(Some(folder.join("history.tsv"))),
            saved: Saved::new(Some(folder.join("playlists.json"))),
            browser,
        };
        Self::with(local, client, music, lrclib, own)
    }

    pub fn with(
        local: Arc<dyn Library>,
        client: HttpClient,
        music: YouTubeMusic,
        lrclib: Lrclib,
        own: Own,
    ) -> io::Result<Self> {
        let shared = Shared::start(local.clone(), music, own.account, own.history, own.saved)?;
        Ok(Self { local, client, shared, lrclib, lyrics: Remembered::default(), browser: own.browser })
    }

    /// Reads the history again if somebody has looked at it.
    fn history_changed(shared: &Shared) {
        let list = shared.known().list(Content::History, HISTORY, HISTORY_NOTE);
        if shared.known().loaded(list).is_some() {
            shared.reload(list);
        }
    }

    /// Looks for songs of transferred playlists until there are none left.
    fn keep_looking(&self) {
        let shared = self.shared.clone();
        in_background(move || {
            let find = |text: &str| shared.music.find(text, Filter::Songs, 8);
            let named = |item: Item| {
                let mut known = shared.known();
                let song = known.song_number(item);
                known.lasting_name(song)
            };
            shared.saved.search(find, named, || Self::saved_changed(&shared));
        });
    }

    /// Playlists of this computer that somebody has looked at are read again.
    fn saved_changed(shared: &Shared) {
        for (number, title, _) in shared.saved.overview() {
            let list = shared.known().list(Content::Saved(number), &title, "");
            if shared.known().loaded(list).is_some() {
                shared.reload(list);
            }
        }
        shared.changed();
    }

    /// Lyrics with times first, then the plain text that YouTube Music itself shows.
    fn look_for_lyrics(&self, id: SongId) -> Result<Option<Lyrics>, Problem> {
        let Some(mut song) = self.song(id) else { return Ok(None) };
        let item = id.is_online().then(|| self.shared.known().song_item(id)).flatten();
        // Shelves of the front page name no length, and without it nothing tells two recordings apart.
        if song.length.is_zero()
            && let Some(item) = &item
            && let Some(Ok(found)) = self.shared.music.look_up(std::slice::from_ref(item)).into_iter().next()
        {
            song.length = found.duration.unwrap_or_default();
            self.shared.known().song_number(found);
        }
        let found = self.lrclib.find(&song.title, &song.artist, song.length);
        if let (Ok(None) | Err(_), Some(item)) = (&found, &item) {
            let text = self.shared.music.lyrics(item);
            if let Ok(Some((text, source))) = text
                && let Some(lyrics) = melofy_content::lyrics::parse(text.as_bytes())
            {
                return Ok(Some(Lyrics { source, ..lyrics }));
            }
        }
        found
    }

    /// Finds the audio of local and online songs. The service is asked on the thread of the song.
    pub fn resolve(&self) -> Arc<Resolve> {
        let (local, client, shared) = (self.local.clone(), self.client.clone(), self.shared.clone());
        Arc::new(move |song| {
            if !song.is_online() {
                return Some(Track::file(0, local.file(song)?).open);
            }
            let id = shared.known().song_item(song)?;
            let (client, shared) = (client.clone(), shared.clone());
            let open = move |cancel: &Cancel| -> io::Result<Box<dyn Source>> {
                let media = shared.music.open(&id);
                let stated = media.as_ref().err().map(|error| match problem(*error) {
                    Problem::Busy if shared.withheld.load(Ordering::Acquire) => Problem::Withheld,
                    other => other,
                });
                if stated.is_none() {
                    shared.withheld.store(false, Ordering::Release);
                }
                shared.known().set_problem(song, stated);
                match media {
                    Ok(media) => {
                        let inner = opener(media, client.clone())(cancel);
                        let inner = inner.map_err(|error| told(&shared, song, false, error))?;
                        Ok(Box::new(Watched { inner, shared: shared.clone(), song, begun: false }))
                    }
                    // Asking again at once is exactly what the service does not want.
                    Err(ProviderError::Busy { .. }) => Err(io::ErrorKind::PermissionDenied.into()),
                    Err(error) => Err(error.into()),
                }
            };
            Some(Arc::new(open) as Arc<OpenSource>)
        })
    }
}

const HISTORY: &str = "History";
const HISTORY_NOTE: &str = "What you heard here";

impl Drop for OnlineLibrary {
    fn drop(&mut self) {
        self.shared.google.cancel();
        self.shared.saved.stop();
        self.shared.history.finish();
    }
}

/// Looks at what the file server answers, which the service itself knows nothing about.
struct Watched {
    inner: Box<dyn Source>,
    shared: Arc<Shared>,
    song: SongId,
    /// Some of the song has arrived.
    begun: bool,
}

/// A refusal of one song from its first byte is about that song. One after the beginning is about
/// this visitor: YouTube then keeps back the rest of every song, and it is left alone for a while.
fn told(shared: &Shared, song: SongId, begun: bool, error: io::Error) -> io::Error {
    if error.kind() == io::ErrorKind::PermissionDenied {
        if begun {
            shared.withheld.store(true, Ordering::Release);
            shared.music.pause();
        }
        let problem = if begun { Problem::Withheld } else { Problem::NotPermitted };
        shared.known().set_problem(song, Some(problem));
    }
    error
}

impl Read for Watched {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.inner.read(buffer).map_err(|error| told(&self.shared, self.song, self.begun, error))?;
        self.begun |= count > 0;
        Ok(count)
    }
}

impl Seek for Watched {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.inner.seek(to)
    }
}

impl Source for Watched {
    fn byte_len(&self) -> Option<u64> {
        self.inner.byte_len()
    }

    fn is_seekable(&self) -> bool {
        self.inner.is_seekable()
    }

    fn loudness(&self) -> Loudness {
        self.inner.loudness()
    }
}

/// For tests: numbers without a search before.
#[doc(hidden)]
impl OnlineLibrary {
    pub fn known_list(&self, item: &str, title: &str) -> PlaylistId {
        self.shared.known().list(Content::Item(ItemId::new(item)), title, "")
    }

    pub fn known_song(&self, video: &str) -> SongId {
        self.shared.known().song_number(Item {
            id: ItemId::new(format!("song:{video}")),
            kind: ItemKind::Track,
            title: video.into(),
            artist: None,
            album: None,
            track_number: None,
            duration: None,
            artwork: None,
            explicit: false,
        })
    }
}

fn problem(error: ProviderError) -> Problem {
    match error {
        ProviderError::NotFound => Problem::NotFound,
        ProviderError::NeedsSignIn => Problem::NeedsSignIn,
        ProviderError::NotPermitted => Problem::NotPermitted,
        ProviderError::Offline => Problem::Offline,
        ProviderError::Busy { .. } => Problem::Busy,
        ProviderError::Unsupported => Problem::Unsupported,
    }
}

impl Library for OnlineLibrary {
    fn albums(&self, filter: &str, sort: Sort) -> Arc<[AlbumId]> {
        self.local.albums(filter, sort)
    }

    fn songs(&self, filter: &str, sort: Sort) -> Arc<[SongId]> {
        self.local.songs(filter, sort)
    }

    fn artists(&self, filter: &str) -> Arc<[ArtistId]> {
        self.local.artists(filter)
    }

    fn playlists(&self, filter: &str) -> Arc<[PlaylistId]> {
        let mut lists = Vec::new();
        {
            let mut known = self.shared.known();
            if self.shared.history.on.load(Ordering::Acquire) {
                lists.push(known.list(Content::History, HISTORY, HISTORY_NOTE));
            }
            if self.shared.account().stage == AccountStage::SignedIn {
                lists.push(known.list(Content::Liked, "Liked songs", "From your account"));
                let mine = known.list(Content::Mine, "", "");
                drop(known);
                lists.extend(self.shared.wanted(mine).lists.iter());
            }
        }
        for (number, title, count) in self.shared.saved.overview() {
            let mut known = self.shared.known();
            let list = known.list(Content::Saved(number), &title, "");
            known.set_note(list, &if count == 1 { "1 song".into() } else { format!("{count} songs") });
            lists.push(list);
        }
        let filter = filter.to_lowercase();
        let fits = |id: &PlaylistId| {
            filter.is_empty()
                || self.shared.known().playlist(*id).is_some_and(|list| list.title.to_lowercase().contains(&filter))
        };
        lists.retain(fits);
        lists.extend(self.local.playlists(&filter).iter());
        lists.into()
    }

    /// For an online song: what its row says about the album, and the colour of its cover.
    fn album(&self, id: AlbumId) -> Option<Album> {
        if id.is_online() { self.shared.known().album(id) } else { self.local.album(id) }
    }

    fn song(&self, id: SongId) -> Option<Song> {
        if id.is_online() { self.shared.known().song(id) } else { self.local.song(id) }
    }

    fn artist(&self, id: ArtistId) -> Option<Artist> {
        self.local.artist(id)
    }

    fn playlist(&self, id: PlaylistId) -> Option<Playlist> {
        if id.is_online() { self.shared.known().playlist(id) } else { self.local.playlist(id) }
    }

    fn album_songs(&self, id: AlbumId) -> Arc<[SongId]> {
        if id.is_online() { Arc::from([]) } else { self.local.album_songs(id) }
    }

    fn playlist_songs(&self, id: PlaylistId) -> Arc<[SongId]> {
        if id.is_online() { self.shared.wanted(id).songs } else { self.local.playlist_songs(id) }
    }

    fn artist_albums(&self, id: ArtistId) -> Arc<[AlbumId]> {
        self.local.artist_albums(id)
    }

    fn cover(&self, id: AlbumId, side: u32) -> Option<Cover> {
        if !id.is_online() {
            return self.local.cover(id, side);
        }
        let artwork = self.shared.known().artwork(id)?;
        let bytes = self.shared.music.artwork(&artwork, Some(side)).ok()?.bytes;
        let cover = picture::cover(&picture::open(&bytes)?, side);
        self.shared.known().set_colour(id, cover.fields[0]);
        Some(cover)
    }

    fn lyrics(&self, id: SongId) -> Option<Arc<Lyrics>> {
        // What the user has beside the song counts more than what others wrote.
        let own = if id.is_online() { None } else { self.local.lyrics(id) };
        own.or_else(|| self.lyrics.of(id, || self.look_for_lyrics(id)))
    }

    fn file(&self, id: SongId) -> Option<PathBuf> {
        if id.is_online() { None } else { self.local.file(id) }
    }

    fn lasting_name(&self, id: SongId) -> Option<String> {
        if id.is_online() { self.shared.known().lasting_name(id) } else { self.local.lasting_name(id) }
    }

    fn song_named(&self, name: &str) -> Option<SongId> {
        if name.contains('\t') { self.shared.known().song_named(name) } else { self.local.song_named(name) }
    }

    fn online(&self) -> Option<&dyn Online> {
        Some(self)
    }

    fn status(&self) -> Option<LibraryStatus> {
        let status = self.local.status()?;
        Some(LibraryStatus { version: status.version + self.shared.version(), ..status })
    }

    fn manage(&self, command: LibraryCommand) {
        match command {
            LibraryCommand::HideExplicit(hide) => {
                let changed = self.shared.known().hide_explicit(hide);
                if changed {
                    self.shared.changed();
                }
            }
            LibraryCommand::Heard(song) => {
                let (Some(name), shared) = (self.lasting_name(song), self.shared.clone()) else { return };
                // A sleeping disk must not hold up the window. Without the thread it is not kept.
                let _ = std::thread::Builder::new().name("melofy-history".into()).spawn(move || {
                    if shared.history.heard(&name) {
                        Self::history_changed(&shared);
                    }
                });
            }
            LibraryCommand::KeepHistory(on) => {
                if self.shared.history.on.swap(on, Ordering::AcqRel) != on {
                    self.shared.changed();
                }
            }
            LibraryCommand::ClearHistory => {
                self.shared.history.clear();
                Self::history_changed(&self.shared);
            }
            LibraryCommand::UndoHistory => {
                self.shared.history.undo();
                Self::history_changed(&self.shared);
            }
            LibraryCommand::Transfer(folder) => {
                if self.shared.saved.take(&folder) {
                    self.keep_looking();
                }
                self.shared.changed();
            }
            LibraryCommand::KeepLooking(true) => self.keep_looking(),
            LibraryCommand::KeepLooking(false) => self.shared.saved.stop(),
            LibraryCommand::DropMissing => {
                self.shared.saved.drop_missing();
                self.shared.changed();
            }
            LibraryCommand::DeletePlaylist(list) => {
                let content = self.shared.known().content(list);
                if let Some(Content::Saved(number)) = content {
                    self.shared.saved.forget(number);
                    self.shared.changed();
                }
            }
            LibraryCommand::UndoPlaylist => {
                self.shared.saved.undo();
                self.shared.changed();
            }
            LibraryCommand::OnlineLyrics(on) => self.lyrics.on.store(on, Ordering::Release),
            command => self.local.manage(command),
        }
    }

    fn on_change(&self, notify: Box<dyn Fn() + Send + Sync>) {
        let notify: Arc<dyn Fn() + Send + Sync> = notify.into();
        let same = notify.clone();
        self.local.on_change(Box::new(move || same()));
        self.shared.listeners.lock().unwrap_or_else(PoisonError::into_inner).push(notify);
    }
}

impl Online for OnlineLibrary {
    fn name(&self) -> &str {
        &self.shared.music.info().name
    }

    fn home(&self) -> PlaylistId {
        self.shared.known().list(Content::Home, "", "")
    }

    fn find(&self, text: &str) -> PlaylistId {
        self.shared.known().list(Content::Search(text.into(), Filter::All), text, "")
    }

    fn find_songs(&self, text: &str) -> PlaylistId {
        self.shared.known().list(Content::Search(text.into(), Filter::Songs), text, "")
    }

    fn suggestions(&self, text: &str) -> PlaylistId {
        self.shared.known().list(Content::Suggestions(text.into()), text, "")
    }

    fn radio(&self, song: SongId) -> Option<PlaylistId> {
        let mut known = self.shared.known();
        let radio = YouTubeMusic::radio(&known.song_item(song)?)?;
        let title = format!("{} radio", known.song(song)?.title);
        Some(known.list(Content::Item(radio), &title, ""))
    }

    fn lists(&self, id: PlaylistId) -> Arc<[PlaylistId]> {
        self.shared.wanted(id).lists
    }

    fn state(&self, id: PlaylistId) -> ListState {
        self.shared.known().state(id)
    }

    fn is_search(&self, id: PlaylistId) -> bool {
        self.shared.known().is_search(id)
    }

    fn reload(&self, id: PlaylistId) {
        self.shared.reload(id);
    }

    fn account(&self) -> &dyn Account {
        self
    }

    fn owner(&self, id: PlaylistId) -> Owner {
        match self.shared.known().content(id) {
            Some(Content::Saved(_)) => Owner::Here,
            Some(Content::History | Content::Liked | Content::Mine) => Owner::Account,
            Some(Content::Item(item)) if item.as_str().starts_with(known::OWN) => Owner::Account,
            _ => Owner::Service,
        }
    }

    fn transfer(&self) -> Transfer {
        self.shared.saved.state()
    }

    fn problem(&self, song: SongId) -> Option<Problem> {
        self.shared.known().problem(song)
    }

    fn lyrics_problem(&self, song: SongId) -> Option<Problem> {
        self.lyrics.problem(song)
    }
}

impl Account for OnlineLibrary {
    fn account_state(&self) -> AccountState {
        self.shared.account()
    }

    fn set_key(&self, id: &str, secret: &str) {
        let mut problem = None;
        if id.is_empty() && secret.is_empty() {
            self.shared.known().forget_account();
            let shared = self.shared.clone();
            return in_background(move || {
                shared.google.forget_key();
                shared.look_at_account(None);
            });
        }
        if !self.shared.google.set_key(id, secret) {
            problem = Some(Problem::Unsupported);
        }
        self.shared.look_at_account(problem);
    }

    fn sign_in(&self) {
        if self.shared.account().stage != AccountStage::SignedOut {
            return;
        }
        self.shared.set_account(AccountState { stage: AccountStage::Waiting, ..AccountState::default() });
        let (shared, browser) = (self.shared.clone(), self.browser.clone());
        in_background(move || {
            let done = shared.google.sign_in(&|page| browser(page));
            shared.known().forget_account();
            shared.look_at_account(done.err().map(problem));
        });
    }

    fn cancel(&self) {
        self.shared.google.cancel();
    }

    fn sign_out(&self) {
        let shared = self.shared.clone();
        in_background(move || {
            shared.google.sign_out();
            shared.known().forget_account();
            shared.look_at_account(None);
        });
    }
}

fn in_background(work: impl FnOnce() + Send + 'static) {
    // Fails only when the computer has no room for one more thread.
    let _ = std::thread::Builder::new().name("melofy-account".into()).spawn(work);
}
