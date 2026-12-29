//! How the window starts. Everything under "test" has no effect unless it is asked for.

use std::path::PathBuf;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    Account,
    Together,
    Connections,
    Theme,
    MiniStrip,
    Albums,
    AlbumOpen,
    /// The front page of the online service.
    Home,
    /// The menu with its names: the drawer, or the panel below "Library".
    Drawer,
    Songs,
    /// Several songs chosen, all columns shown.
    Chosen,
    Artists,
    Artist,
    Playlists,
    Playlist,
    Queue,
    Menu,
    Sort,
    Settings,
    About,
    Search,
    /// The search before anything is typed.
    Ideas,
    /// One of the lists, narrowed to what a search found.
    Filtered,
    /// A message with a way back.
    Undo,
    Scanning,
    /// The disk with the music is not connected.
    Away,
    /// Names in several scripts, wherever names can stand.
    Names,
    /// A narrow window.
    Strip,
    Lyrics,
    /// Beside the list.
    LyricsSide,
    LyricsLine,
    LyricsLong,
    LyricsScripts,
    LyricsNone,
    Compact,
    Large,
    Empty,
    Playback,
    Sound,
    Equaliser,
    /// The settings of the lyrics.
    Words,
    Outside,
    Keyboard,
    Timer,
}

impl Scene {
    pub const ALL: [(&'static str, Scene); 44] = [
        ("albums", Scene::Albums),
        ("album-open", Scene::AlbumOpen),
        ("home", Scene::Home),
        ("drawer", Scene::Drawer),
        ("songs", Scene::Songs),
        ("chosen", Scene::Chosen),
        ("artists", Scene::Artists),
        ("artist", Scene::Artist),
        ("playlists", Scene::Playlists),
        ("playlist", Scene::Playlist),
        ("queue", Scene::Queue),
        ("menu", Scene::Menu),
        ("sort", Scene::Sort),
        ("settings", Scene::Settings),
        ("about", Scene::About),
        ("account", Scene::Account),
        ("together", Scene::Together),
        ("connections", Scene::Connections),
        ("theme", Scene::Theme),
        ("mini-strip", Scene::MiniStrip),
        ("search", Scene::Search),
        ("ideas", Scene::Ideas),
        ("filtered", Scene::Filtered),
        ("undo", Scene::Undo),
        ("scanning", Scene::Scanning),
        ("away", Scene::Away),
        ("names", Scene::Names),
        ("strip", Scene::Strip),
        ("lyrics", Scene::Lyrics),
        ("lyrics-side", Scene::LyricsSide),
        ("lyrics-line", Scene::LyricsLine),
        ("lyrics-long", Scene::LyricsLong),
        ("lyrics-scripts", Scene::LyricsScripts),
        ("lyrics-none", Scene::LyricsNone),
        ("compact", Scene::Compact),
        ("large", Scene::Large),
        ("empty", Scene::Empty),
        ("playback", Scene::Playback),
        ("sound", Scene::Sound),
        ("equaliser", Scene::Equaliser),
        ("words", Scene::Words),
        ("outside", Scene::Outside),
        ("keyboard", Scene::Keyboard),
        ("timer", Scene::Timer),
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Renderer {
    /// With the graphics card. Its driver takes about 80 MB inside the program.
    FemtoVg,
    /// Without it: a quarter of the memory, and only what has changed is drawn again.
    Software,
}

#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Logical pixels. The scenes `Strip` and `Large` bring their own size if this is `None`.
    pub size: Option<(f32, f32)>,
    pub scene: Option<Scene>,
    /// `None` follows the settings.
    pub reduced_motion: Option<bool>,
    /// `None` follows the settings.
    pub light: Option<bool>,
    /// The menu floats. `None` follows the settings.
    pub floating: Option<bool>,
    /// `None` decides by the size of the screen.
    pub renderer: Option<Renderer>,
    /// Name of this Melofy among several, for the media controls, the icon beside the clock and a
    /// second start. Without it, the window stays alone.
    pub key: Option<String>,
    /// Starts without the window, as an icon beside the clock.
    pub tray: bool,
    pub test: TestOptions,
}

#[derive(Clone, Debug)]
pub struct TestOptions {
    /// Writes the window as a PNG file, then quits.
    pub snapshot: Option<PathBuf>,
    /// Time between showing the scene and the snapshot.
    pub settle: Duration,
    pub scale_factor: Option<f32>,
    /// Writes the time of each drawn frame, for `seconds`, then quits. Registers a rendering
    /// notifier, so use it only to count frames.
    pub frames: Option<PathBuf>,
    /// Quits after this time.
    pub seconds: Option<f32>,
    /// Scrolls quickly through all songs.
    pub scroll: bool,
    /// Opens and closes each screen this many times and prints private memory.
    pub cycles: Option<u32>,
    /// Goes through the program with the keyboard, says what worked, then quits.
    pub walk: bool,
    /// The same with the online service, which must be reachable. Pictures go into this folder.
    pub walk_online: Option<PathBuf>,
    /// Fixed side of the large cover, for memory measurements with a known picture.
    pub cover_side: Option<u32>,
    /// Test windows do not take the focus.
    pub passive: bool,
}

impl Default for TestOptions {
    fn default() -> Self {
        Self {
            snapshot: None,
            settle: Duration::from_millis(900),
            scale_factor: None,
            frames: None,
            seconds: None,
            scroll: false,
            cycles: None,
            walk: false,
            walk_online: None,
            cover_side: None,
            passive: false,
        }
    }
}

impl Options {
    pub const HELP: &'static str = "\
  --size 1280x800          size of the window in logical pixels
  --scene NAME             albums album-open home drawer songs chosen artists artist playlists
                           playlist queue menu sort settings about search filtered undo
                           scanning away names strip lyrics lyrics-side lyrics-line
                           lyrics-long lyrics-scripts lyrics-none compact large empty
                           playback words sound equaliser outside keyboard timer
                           account together connections theme mini-strip
  --menu left|floating     instead of the settings
  --appearance light|dark  instead of the settings
  --reduced-motion on|off  instead of the settings
  --renderer femtovg|software
  --tray                   start as an icon beside the clock, without the window
  --snapshot FILE.png      write the window to a file, then quit
  --settle MS              wait before the snapshot (900)
  --scale FACTOR           for example 1.5
  --frames FILE.csv        log drawn frames; needs --seconds
  --seconds N              quit after N seconds
  --scroll                 scroll through all songs
  --cycles N               open and close each screen N times, print private memory
  --cover-side N           fixed cover size, for memory measurements
  --walk                   test the keyboard, then quit
  --walk-online FOLDER     play music from YouTube Music by keyboard, write pictures, then quit
  --passive                do not take the focus";

    /// Reads the switches above. Returns the ones it does not know, for the calling program.
    pub fn from_args(args: impl IntoIterator<Item = String>) -> Result<(Self, Vec<String>), String> {
        let mut options = Self::default();
        let mut rest = Vec::new();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            let mut value = || args.next().ok_or(format!("{arg} needs a value"));
            let test = &mut options.test;
            match arg.as_str() {
                "--size" => {
                    let text = value()?;
                    let (w, h) = text.split_once('x').ok_or("--size looks like 1280x800")?;
                    options.size = Some((number(w)?, number(h)?));
                }
                "--scene" => {
                    let name = value()?;
                    let found = Scene::ALL.iter().find(|(known, _)| *known == name);
                    options.scene = Some(found.ok_or(format!("unknown scene {name}"))?.1);
                }
                "--reduced-motion" => options.reduced_motion = Some(value()? == "on"),
                "--menu" => options.floating = Some(value()? == "floating"),
                "--appearance" => options.light = Some(value()? == "light"),
                "--tray" => options.tray = true,
                "--renderer" => {
                    options.renderer = Some(match value()?.as_str() {
                        "femtovg" => Renderer::FemtoVg,
                        "software" => Renderer::Software,
                        other => return Err(format!("unknown renderer {other}")),
                    })
                }
                "--snapshot" => (test.snapshot, test.passive) = (Some(value()?.into()), true),
                "--settle" => test.settle = Duration::from_millis(number(&value()?)?),
                "--scale" => test.scale_factor = Some(number::<f32>(&value()?)?.clamp(0.5, 4.0)),
                "--frames" => (test.frames, test.passive) = (Some(value()?.into()), true),
                "--seconds" => test.seconds = Some(number::<f32>(&value()?)?.clamp(0.0, 86_400.0)),
                "--scroll" => test.scroll = true,
                "--cycles" => (test.cycles, test.passive) = (Some(number(&value()?)?), true),
                "--cover-side" => test.cover_side = Some(number::<u32>(&value()?)?.clamp(16, 2_000)),
                "--walk" => (test.walk, test.passive) = (true, true),
                "--walk-online" => (test.walk_online, test.passive) = (Some(value()?.into()), true),
                "--passive" => test.passive = true,
                _ => rest.push(arg),
            }
        }
        Ok((options, rest))
    }
}

fn number<T: std::str::FromStr>(text: &str) -> Result<T, String> {
    text.trim().parse().map_err(|_| format!("{text} is not a number"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switches() {
        let args = "--size 720x800 --scene lyrics --snapshot a.png --songs x".split(' ').map(String::from);
        let (options, rest) = Options::from_args(args).unwrap();
        assert_eq!(options.size, Some((720.0, 800.0)));
        assert_eq!(options.scene, Some(Scene::Lyrics));
        assert!(options.test.passive);
        assert_eq!(rest, ["--songs", "x"]);
        assert!(Options::from_args(["--size".to_string()]).is_err());
    }
}
