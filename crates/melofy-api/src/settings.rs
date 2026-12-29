//! What the user can set. Defaults, limits and storage are in `melofy-core`.

use crate::Sort;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Appearance {
    /// As Windows shows its programs.
    System,
    Dark,
    #[default]
    Light,
}

/// What lies behind the glass, and the colour of what is chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Theme {
    /// The cover of the song that plays.
    #[default]
    Cover,
    Rose,
    Sunset,
    Forest,
    Ocean,
    Violet,
    Graphite,
    /// Made from one colour of the user.
    Own,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Motion {
    /// As set under "Animation effects" in Windows.
    #[default]
    System,
    Full,
    Less,
}

/// Where the main menu is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum MenuPlace {
    /// A slim rail of glass at the left edge.
    #[default]
    Left,
    /// A pill of glass that floats at the top.
    Floating,
}

/// What the panel beside the list shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Side {
    None,
    Lyrics,
    #[default]
    Queue,
}

/// Columns of the song table beside the title, which is always there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SongColumns {
    pub number: bool,
    pub album: bool,
    pub year: bool,
    pub time: bool,
}

/// What happens where one song ends and the next one begins. Songs of one album always follow
/// each other directly.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Between {
    /// Without a gap.
    #[default]
    Gapless,
    /// Both are heard for `blend_seconds`.
    Blend,
    /// A second of silence.
    Pause,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum StartPage {
    /// The front page of the online service.
    #[default]
    Home,
    Albums,
    Songs,
    Artists,
    Playlists,
}

/// Speakers, headphones and the like.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutputDevice {
    /// Stays the same after a restart.
    pub id: String,
    pub name: String,
}

/// Bands of the equaliser, from the deepest to the highest.
pub const BANDS: usize = 10;
/// How far a band can be moved up or down, in decibels.
pub const BAND_RANGE: f32 = 12.0;
pub const SPEEDS: std::ops::RangeInclusive<f32> = 0.5..=2.0;
pub const BLENDS: std::ops::RangeInclusive<f32> = 1.0..=12.0;
/// Size of the lyrics, and seconds by which they can come later or earlier.
pub const LYRIC_SIZES: std::ops::RangeInclusive<f32> = 0.8..=1.25;
pub const LYRIC_SHIFTS: std::ops::RangeInclusive<f32> = -15.0..=15.0;
/// Size of everything in the window.
pub const ZOOMS: std::ops::RangeInclusive<f32> = 0.8..=1.5;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub appearance: Appearance,
    pub motion: Motion,
    pub menu: MenuPlace,
    pub side: Side,
    pub album_sort: Sort,
    pub song_sort: Sort,
    pub song_columns: SongColumns,
    /// The volume of last time, 0 to 1.
    pub volume: f32,
    /// Start with `volume`; otherwise always with `start_volume`.
    pub keep_volume: bool,
    pub start_volume: f32,

    pub equaliser: bool,
    /// Decibels.
    pub bands: [f32; BANDS],
    /// All songs equally loud.
    pub same_loudness: bool,
    pub mono: bool,
    /// -1.0 only left, 1.0 only right.
    pub balance: f32,
    /// `None`: the one that Windows uses.
    pub device: Option<OutputDevice>,

    pub between: Between,
    pub blend_seconds: f32,
    /// 1.0 is the usual speed.
    pub speed: f32,
    pub skip_silence: bool,
    pub soft_pause: bool,
    /// Goes on with similar songs when the queue has ended.
    pub autoplay: bool,
    /// Brings back the queue and the place in the song at the next start.
    pub resume: bool,
    pub hide_explicit: bool,

    /// Looks on the internet for lyrics that the files do not have.
    pub online_lyrics: bool,
    /// 1.0 is the usual size.
    pub lyric_size: f32,
    /// Seconds by which all lyrics come later.
    pub lyric_shift: f32,
    /// The same in milliseconds for single songs, with their lasting names. The newest is last.
    pub lyric_shifts: Vec<(String, i32)>,

    /// Writes down on this computer what is heard.
    pub keep_history: bool,
    /// Asks once a day whether there is a new Melofy.
    pub look_for_updates: bool,
    /// Lasting names of the songs that were played last, one for each album. The newest is first.
    pub recent: Vec<String>,

    /// Shows in Discord what plays, under this application ID.
    pub discord: bool,
    pub discord_application: String,
    /// How the others see the user while they listen together, and the server they meet at. Without
    /// one they meet in the home network.
    pub together_name: String,
    pub together_server: String,

    pub theme: Theme,
    /// For `Theme::Own`: `#RRGGBB`.
    pub own_colour: String,
    /// The mini player as a slim strip instead of a card.
    pub mini_strip: bool,
    pub mini_on_top: bool,
    /// Its upper left corner on the screen, once it was moved.
    pub mini_place: Option<(i32, i32)>,

    /// Closing the window leaves the music playing.
    pub tray: bool,
    /// Starts with Windows.
    pub autostart: bool,
    pub start_page: StartPage,
    pub zoom: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            appearance: Appearance::default(),
            motion: Motion::default(),
            menu: MenuPlace::default(),
            side: Side::default(),
            album_sort: Sort::default(),
            song_sort: Sort::default(),
            song_columns: SongColumns { number: true, album: true, year: false, time: true },
            volume: 0.6,
            keep_volume: true,
            start_volume: 0.6,
            equaliser: false,
            bands: [0.0; BANDS],
            same_loudness: true,
            mono: false,
            balance: 0.0,
            device: None,
            between: Between::default(),
            blend_seconds: 5.0,
            speed: 1.0,
            skip_silence: false,
            soft_pause: true,
            autoplay: true,
            resume: true,
            hide_explicit: false,
            online_lyrics: true,
            lyric_size: 1.0,
            lyric_shift: 0.0,
            lyric_shifts: Vec::new(),
            keep_history: true,
            look_for_updates: true,
            recent: Vec::new(),
            discord: false,
            discord_application: String::new(),
            together_name: String::new(),
            together_server: String::new(),
            theme: Theme::default(),
            own_colour: String::new(),
            mini_strip: false,
            mini_on_top: true,
            mini_place: None,
            tray: false,
            autostart: false,
            start_page: StartPage::default(),
            zoom: 1.0,
        }
    }
}

/// The settings as the window sees them. Setting a value stores it.
pub trait Preferences: Send + Sync {
    fn get(&self) -> Settings;
    /// Values outside their limits are moved to the nearest limit.
    fn set(&self, settings: Settings);
}

/// Where the texts of the settings, and of what else is to be remembered, are kept.
pub trait SettingStorage: Send + Sync {
    fn load(&self, name: &str) -> Option<String>;
    fn save(&self, name: &'static str, value: String);
}
