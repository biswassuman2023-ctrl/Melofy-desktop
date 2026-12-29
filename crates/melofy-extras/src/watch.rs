//! Follows the player for Discord and Last.fm, on one thread that sleeps while nothing changes.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use melofy_api::{DiscordState, Library, PlayState, Player, PlayerSnapshot, SongId};

use crate::discord::{Discord, Open, Shown};
use crate::last_fm::{Heard, LastFm};

/// Last.fm counts a song after half of it or after four minutes, and none that is shorter than
/// thirty seconds.
const ENOUGH: Duration = Duration::from_secs(4 * 60);
const SHORTEST: Duration = Duration::from_secs(30);

pub struct Watch {
    player: Arc<dyn Player>,
    library: Arc<dyn Library>,
    pub last_fm: LastFm,
    open: Box<dyn Fn() -> Open + Send + Sync>,
    told: Box<dyn Fn() + Send + Sync>,
    wish: Mutex<Wish>,
    news: Condvar,
}

#[derive(Default)]
struct Wish {
    /// The application ID, while it is on.
    discord: Option<String>,
    last_fm: bool,
    state: DiscordState,
    changed: bool,
    running: bool,
    ended: bool,
}

/// How much of the present song was heard.
struct Listen {
    song: SongId,
    about: Heard,
    length: Duration,
    heard: Duration,
    counted: bool,
    announced: bool,
}

fn now() -> Duration {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default()
}

/// Half of the song, or four minutes. `None` for songs that do not count.
fn enough(length: Duration) -> Option<Duration> {
    match length {
        Duration::ZERO => Some(ENOUGH),
        _ if length <= SHORTEST => None,
        _ => Some(ENOUGH.min(length / 2)),
    }
}

/// YouTube calls the channels of artists "Name - Topic".
fn plain(artist: &str) -> String {
    artist.trim().trim_end_matches(" - Topic").to_owned()
}

impl Watch {
    pub fn new(
        player: Arc<dyn Player>,
        library: Arc<dyn Library>,
        last_fm: LastFm,
        open: Box<dyn Fn() -> Open + Send + Sync>,
        told: Box<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self { player, library, last_fm, open, told, wish: Mutex::default(), news: Condvar::new() }
    }

    fn wish(&self) -> MutexGuard<'_, Wish> {
        self.wish.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn state(&self) -> DiscordState {
        self.wish().state
    }

    pub fn wanted(&self) -> Option<String> {
        self.wish().discord.clone()
    }

    /// The thread lives only as long as somebody needs it.
    pub fn configure(self: &Arc<Self>, discord: Option<String>, last_fm: bool) {
        let mut wish = self.wish();
        if wish.discord == discord && wish.last_fm == last_fm {
            return;
        }
        if wish.discord != discord {
            wish.state = if discord.is_some() { DiscordState::Waiting } else { DiscordState::Off };
        }
        (wish.discord, wish.last_fm, wish.changed) = (discord, last_fm, true);
        if !wish.running && (wish.discord.is_some() || wish.last_fm) {
            let watch = self.clone();
            wish.running = thread::Builder::new().name("melofy-watch".into()).spawn(move || watch.run()).is_ok();
        }
        self.news.notify_all();
    }

    pub fn changed(&self) {
        let mut wish = self.wish();
        if wish.running {
            wish.changed = true;
            self.news.notify_all();
        }
    }

    pub fn end(&self) {
        self.wish().ended = true;
        self.last_fm.cancel();
        self.news.notify_all();
    }

    fn run(&self) {
        let mut listen: Option<Listen> = None;
        let mut discord: Option<(String, Discord)> = None;
        let (mut before, mut sounding) = (Instant::now(), false);
        let mut wait: Option<Duration> = Some(Duration::ZERO);
        loop {
            let (application, last_fm) = {
                let mut wish = self.wish();
                while !wish.changed && !wish.ended && wait != Some(Duration::ZERO) {
                    wish = match wait {
                        None => self.news.wait(wish).unwrap_or_else(PoisonError::into_inner),
                        Some(time) => {
                            wait = Some(Duration::ZERO);
                            self.news.wait_timeout(wish, time).unwrap_or_else(PoisonError::into_inner).0
                        }
                    };
                }
                wish.changed = false;
                if wish.ended || wish.discord.is_none() && !wish.last_fm {
                    wish.running = false;
                    return;
                }
                (wish.discord.clone(), wish.last_fm)
            };
            let snapshot = self.player.player();
            let time = Instant::now();
            if sounding && let Some(listen) = &mut listen {
                listen.heard += time - before;
            }
            (before, sounding) = (time, snapshot.state == PlayState::Playing);
            wait = None;
            let mut again = |time: Duration| wait = Some(wait.map_or(time, |now: Duration| now.min(time)));
            if last_fm {
                self.count(&mut listen, &snapshot, &mut again);
            } else {
                listen = None;
            }
            if discord.as_ref().map(|(id, _)| id) != application.as_ref() {
                discord = application.map(|id| (id.clone(), Discord::new(&id, (self.open)())));
            }
            if let Some((id, discord)) = &mut discord {
                let shown = self.shown(&snapshot);
                if let Some(time) = discord.show(shown.as_ref()) {
                    again(time.max(Duration::from_millis(20)));
                }
                let state = match (discord.wrong, discord.connected()) {
                    (true, _) => DiscordState::WrongId,
                    (_, true) => DiscordState::Connected,
                    _ => DiscordState::Waiting,
                };
                let mut wish = self.wish();
                if wish.discord.as_ref() == Some(id) && std::mem::replace(&mut wish.state, state) != state {
                    drop(wish);
                    (self.told)();
                }
            }
        }
    }

    fn count(&self, listen: &mut Option<Listen>, snapshot: &PlayerSnapshot, again: &mut impl FnMut(Duration)) {
        let Some(song) = &snapshot.song else {
            *listen = None;
            return;
        };
        // The same song from its beginning, after it had counted, is heard once more.
        let begins = |listen: &Listen| {
            listen.song != song.id || listen.counted && snapshot.position.now() < Duration::from_secs(2)
        };
        if listen.as_ref().is_none_or(begins) && snapshot.state == PlayState::Playing {
            *listen = Some(Listen {
                song: song.id,
                about: Heard {
                    title: song.title.to_string(),
                    artist: plain(&song.artist),
                    album: song.album_title.to_string(),
                    seconds: song.length.as_secs(),
                    began: now().as_secs(),
                },
                length: song.length,
                heard: Duration::ZERO,
                counted: false,
                announced: false,
            });
        }
        let Some(listen) = listen.as_mut().filter(|listen| listen.song == song.id) else { return };
        if listen.about.artist.is_empty() || snapshot.state != PlayState::Playing {
            return;
        }
        let mut done = Ok(());
        if !std::mem::replace(&mut listen.announced, true) {
            done = self.last_fm.now(&listen.about);
        }
        if let Some(enough) = enough(listen.length).filter(|_| !listen.counted) {
            if listen.heard >= enough {
                listen.counted = true;
                done = self.last_fm.add(listen.about.clone());
            } else {
                again(enough - listen.heard + Duration::from_millis(5));
            }
        }
        if done == Err(melofy_api::Problem::NeedsSignIn) && self.last_fm.is_signed_in() {
            // The user has taken the permission back on the page of Last.fm.
            self.last_fm.sign_out();
            self.wish().last_fm = false;
            (self.told)();
        }
    }

    fn shown(&self, snapshot: &PlayerSnapshot) -> Option<Shown> {
        let song = snapshot.song.as_ref().filter(|_| snapshot.state == PlayState::Playing)?;
        let position = snapshot.position.now();
        let start = now().saturating_sub(position).as_millis() as u64;
        // The sixth part is where an online song has its picture from.
        let name = self.library.lasting_name(song.id).unwrap_or_default();
        let picture = name.split('\t').nth(5).and_then(|art| art.strip_prefix("cover:")).unwrap_or_default();
        Some(Shown {
            title: song.title.to_string(),
            artist: plain(&song.artist),
            album: song.album_title.to_string(),
            picture: picture.strip_prefix("https://").map_or_else(String::new, |rest| format!("https://{rest}")),
            start,
            end: (!song.length.is_zero()).then(|| start + song.length.as_millis() as u64),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_of_a_song_or_four_minutes() {
        let seconds = |seconds| enough(Duration::from_secs(seconds)).map(|time| time.as_secs());
        assert_eq!([0, 30, 200, 480, 3600].map(seconds), [Some(240), None, Some(100), Some(240), Some(240)]);
    }
}
