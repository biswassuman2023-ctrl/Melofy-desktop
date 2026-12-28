//! The playback prototype: a player for the console, made of the same parts as the window.
//!
//!     melofy-play [--volume 0-100] [FILE or FOLDER ...]
//!
//! Folders are read through the local provider, so this also tries the provider contract. Without
//! a path, the eight generated songs play.

use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use melofy_api::*;
use melofy_core::{Session, opener};
use melofy_engine::{Config, CpalOutput};
use melofy_net::HttpClient;
use melofy_provider_api::{Container, ItemId, ItemKind, MediaHandle, MediaLocation, Provider};
use melofy_providers::LocalFolder;

const HELP: &str = "\
melofy-play [--volume 0-100] [FILE or FOLDER ...]

While it plays, type a letter and press Enter:
  p  pause or go on      n  next song         b  previous song
  +  10 seconds on       -  10 seconds back   s 90  go to second 90
  v 40  volume 40 %      x  shuffle on or off r  repeat all on or off
  l  list the queue      q  quit
Enter alone shows what is playing.";

/// More songs than anyone tries in a prototype; protects against a whole disk by mistake.
const MAX_SONGS: usize = 5_000;

/// The songs from the command line, as a library with one playlist.
#[derive(Default)]
struct Shelf {
    songs: Vec<(Song, MediaHandle)>,
}

impl Shelf {
    fn add(&mut self, title: &str, artist: &str, length: Duration, media: MediaHandle) {
        let song = Song {
            id: SongId(self.songs.len() as u32),
            title: title.into(),
            artist: artist.into(),
            album: AlbumId(0),
            album_title: "".into(),
            track: 0,
            length,
            playable: true,
        };
        self.songs.push((song, media));
    }

    fn add_file(&mut self, path: &Path) {
        let title = path.file_stem().unwrap_or_default().to_string_lossy();
        let container = path.extension().and_then(|e| Container::from_extension(&e.to_string_lossy()));
        let media = MediaHandle {
            location: MediaLocation::File(path.into()),
            container,
            length: None,
            seekable: true,
        };
        self.add(&title, "", Duration::ZERO, media);
    }

    /// Everything in the folder and below, in the order of the provider.
    fn add_folder(&mut self, provider: &dyn Provider, parent: Option<&ItemId>) {
        let mut from = Some(0);
        while let Some(offset) = from.filter(|_| self.songs.len() < MAX_SONGS) {
            let page = match provider.list(parent, offset, 200) {
                Ok(page) => page,
                Err(error) => return eprintln!("{}: {error}", provider.info().name),
            };
            for item in page.items {
                if item.kind != ItemKind::Track {
                    self.add_folder(provider, Some(&item.id));
                    continue;
                }
                match provider.open(&item.id) {
                    Ok(media) => {
                        let artist = item.artist.unwrap_or_default();
                        self.add(&item.title, &artist, item.duration.unwrap_or_default(), media);
                    }
                    Err(error) => eprintln!("{}: {error}", item.title),
                }
            }
            from = page.next;
        }
    }
}

impl Library for Shelf {
    fn albums(&self, _: &str, _: Sort) -> Arc<[AlbumId]> {
        Arc::new([])
    }
    fn songs(&self, _: &str, _: Sort) -> Arc<[SongId]> {
        self.songs.iter().map(|s| s.0.id).collect()
    }
    fn artists(&self, _: &str) -> Arc<[ArtistId]> {
        Arc::new([])
    }
    fn playlists(&self, _: &str) -> Arc<[PlaylistId]> {
        Arc::new([PlaylistId(0)])
    }
    fn album(&self, _: AlbumId) -> Option<Album> {
        None
    }
    fn song(&self, id: SongId) -> Option<Song> {
        self.songs.get(id.0 as usize).map(|s| s.0.clone())
    }
    fn artist(&self, _: ArtistId) -> Option<Artist> {
        None
    }
    fn playlist(&self, _: PlaylistId) -> Option<Playlist> {
        None
    }
    fn album_songs(&self, _: AlbumId) -> Arc<[SongId]> {
        Arc::new([])
    }
    fn playlist_songs(&self, _: PlaylistId) -> Arc<[SongId]> {
        self.songs("", Sort::default())
    }
    fn artist_albums(&self, _: ArtistId) -> Arc<[AlbumId]> {
        Arc::new([])
    }
    fn cover(&self, _: AlbumId, _: u32) -> Option<Cover> {
        None
    }
    fn lyrics(&self, _: SongId) -> Option<Arc<Lyrics>> {
        None
    }
    fn file(&self, _: SongId) -> Option<PathBuf> {
        None
    }
}

fn clock(time: Duration) -> String {
    format!("{}:{:02}", time.as_secs() / 60, time.as_secs() % 60)
}

fn show(player: &PlayerSnapshot) {
    let state = match player.state {
        PlayState::Idle => "stopped",
        PlayState::Buffering => "loading",
        PlayState::Playing => "playing",
        PlayState::Paused => "paused",
    };
    let title = player.song.as_ref().map_or("nothing", |s| &s.title);
    println!("[{state}] {title}  {}", clock(player.position.now()));
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut volume = 0.4;
    let mut paths = Vec::new();
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--help" | "-h") => {
                println!("{HELP}");
                return Ok(());
            }
            Some("--volume") => {
                let value = args.next().and_then(|v| v.to_str()?.parse::<u8>().ok());
                volume = f32::from(value.ok_or("--volume needs a number from 0 to 100")?.min(100)) / 100.0;
            }
            _ => paths.push(PathBuf::from(arg)),
        }
    }
    if paths.is_empty() {
        let folder = std::env::current_exe()?.with_file_name("songs");
        println!("Preparing the generated songs (some seconds, only once) ...");
        paths = melofy_demo::write_songs(&folder)?;
        println!("The first three songs are one piece of music, cut twice. The cuts must be inaudible.");
    }

    let mut shelf = Shelf::default();
    for path in &paths {
        if path.is_dir() {
            let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
            shelf.add_folder(&LocalFolder::new("folder", name, path), None);
        } else {
            shelf.add_file(path);
        }
    }
    if shelf.songs.is_empty() {
        return Err("no songs found".into());
    }
    println!("{} songs. Type ? and Enter for the keys.", shelf.songs.len());

    let shelf = Arc::new(shelf);
    let (songs, client) = (shelf.clone(), HttpClient::new());
    let resolve = move |song: SongId| {
        songs.songs.get(song.0 as usize).map(|s| opener(s.1.clone(), client.clone()))
    };
    let session = Arc::new(Session::with(
        shelf.clone(),
        Arc::new(resolve),
        Box::new(CpalOutput::default()),
        Config::default(),
        volume,
    )?);

    let watched = Arc::downgrade(&session);
    let last = std::sync::Mutex::new((None, PlayState::Idle, 0));
    session.on_change(Box::new(move || {
        let Some(session) = watched.upgrade() else { return };
        let player = session.player();
        let mut last = last.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(notice) = player.notice.as_ref().filter(|n| n.serial != last.2) {
            println!("! {:?}: {}", notice.problem, notice.song.as_deref().unwrap_or(""));
            last.2 = notice.serial;
        }
        let now = (player.song.as_ref().map(|s| s.id), player.state);
        if now != (last.0, last.1) && now.1 != PlayState::Buffering {
            (last.0, last.1) = now;
            show(&player);
        }
    }));
    session.send(Command::PlayPlaylist { playlist: PlaylistId(0) });

    for line in std::io::stdin().lock().lines() {
        let line = line?;
        let (key, value) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
        let number = value.trim().parse::<u32>().ok();
        let player = session.player();
        session.send(match (key, number) {
            ("p", _) => Command::TogglePlay,
            ("n", _) => Command::Next,
            ("b", _) => Command::Previous,
            ("+", _) => Command::SeekBy(10),
            ("-", _) => Command::SeekBy(-10),
            ("s", Some(second)) => Command::SeekTo(Duration::from_secs(second.into())),
            ("v", Some(percent)) => Command::SetVolume(percent.min(100) as f32 / 100.0),
            ("x", _) => Command::SetShuffle(!player.shuffle),
            ("r", _) => {
                Command::SetRepeat(if player.repeat == Repeat::Off { Repeat::All } else { Repeat::Off })
            }
            ("l", _) => {
                for entry in session.queue().upcoming.iter().take(20) {
                    println!("  {}", shelf.song(entry.song).map_or("?".into(), |s| s.title));
                }
                continue;
            }
            ("q", _) => return Ok(()),
            ("", _) => {
                show(&player);
                continue;
            }
            _ => {
                println!("{HELP}");
                continue;
            }
        });
    }
    // The input has ended without "q", for example when started without a console: play to the end.
    while session.player().state != PlayState::Idle {
        std::thread::sleep(Duration::from_millis(200));
    }
    Ok(())
}
