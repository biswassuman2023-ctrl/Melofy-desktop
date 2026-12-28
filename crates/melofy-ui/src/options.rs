//! How the window starts. Everything under "test" has no effect unless it is asked for.

use std::path::PathBuf;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    Albums,
    AlbumOpen,
    Songs,
    Artists,
    Artist,
    Playlists,
    Playlist,
    Queue,
    Menu,
    About,
    Search,
    /// Names in several scripts, wherever names can stand.
    Names,
    Strip,
    Lyrics,
    LyricsLine,
    LyricsLong,
    LyricsScripts,
    LyricsNone,
    Compact,
    Large,
    Empty,
}

impl Scene {
    pub const ALL: [(&'static str, Scene); 21] = [
        ("albums", Scene::Albums),
        ("album-open", Scene::AlbumOpen),
        ("songs", Scene::Songs),
        ("artists", Scene::Artists),
        ("artist", Scene::Artist),
        ("playlists", Scene::Playlists),
        ("playlist", Scene::Playlist),
        ("queue", Scene::Queue),
        ("menu", Scene::Menu),
        ("about", Scene::About),
        ("search", Scene::Search),
        ("names", Scene::Names),
        ("strip", Scene::Strip),
        ("lyrics", Scene::Lyrics),
        ("lyrics-line", Scene::LyricsLine),
        ("lyrics-long", Scene::LyricsLong),
        ("lyrics-scripts", Scene::LyricsScripts),
        ("lyrics-none", Scene::LyricsNone),
        ("compact", Scene::Compact),
        ("large", Scene::Large),
        ("empty", Scene::Empty),
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Renderer {
    #[default]
    FemtoVg,
    Software,
}

#[derive(Clone, Debug)]
pub struct Options {
    /// Logical pixels. The scenes `Strip` and `Large` bring their own size if this is `None`.
    pub size: Option<(f32, f32)>,
    pub scene: Option<Scene>,
    /// `None` follows Windows.
    pub reduced_motion: Option<bool>,
    pub renderer: Renderer,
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
    pub atmosphere_fps: u32,
    /// Fixed side of the Stage cover, for memory measurements with a known picture.
    pub cover_side: Option<u32>,
    /// Test windows do not take the focus.
    pub passive: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self { size: None, scene: None, reduced_motion: None, renderer: Renderer::default(), test: TestOptions::default() }
    }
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
            atmosphere_fps: 15,
            cover_side: None,
            passive: false,
        }
    }
}

impl Options {
    pub const HELP: &'static str = "\
  --size 1280x800          size of the window in logical pixels
  --scene NAME             albums album-open songs artists artist playlists playlist queue menu
                           about search names strip lyrics lyrics-line lyrics-long
                           lyrics-scripts lyrics-none compact large empty
  --reduced-motion on|off  instead of the Windows setting
  --renderer femtovg|software
  --snapshot FILE.png      write the window to a file, then quit
  --settle MS              wait before the snapshot (900)
  --scale FACTOR           for example 1.5
  --frames FILE.csv        log drawn frames; needs --seconds
  --seconds N              quit after N seconds
  --scroll                 scroll through all songs
  --cycles N               open and close each screen N times, print private memory
  --atmosphere-fps N       15 by default
  --cover-side N           fixed cover size, for memory measurements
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
                "--renderer" => {
                    options.renderer = match value()?.as_str() {
                        "femtovg" => Renderer::FemtoVg,
                        "software" => Renderer::Software,
                        other => return Err(format!("unknown renderer {other}")),
                    }
                }
                "--snapshot" => (test.snapshot, test.passive) = (Some(value()?.into()), true),
                "--settle" => test.settle = Duration::from_millis(number(&value()?)?),
                "--scale" => test.scale_factor = Some(number::<f32>(&value()?)?.clamp(0.5, 4.0)),
                "--frames" => (test.frames, test.passive) = (Some(value()?.into()), true),
                "--seconds" => test.seconds = Some(number::<f32>(&value()?)?.clamp(0.0, 86_400.0)),
                "--scroll" => test.scroll = true,
                "--cycles" => (test.cycles, test.passive) = (Some(number(&value()?)?), true),
                "--atmosphere-fps" => test.atmosphere_fps = number::<u32>(&value()?)?.clamp(1, 60),
                "--cover-side" => test.cover_side = Some(number::<u32>(&value()?)?.clamp(16, 2_000)),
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
