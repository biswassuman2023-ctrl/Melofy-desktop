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
        }
    }
}

/// The settings as the window sees them. Setting a value stores it.
pub trait Preferences: Send + Sync {
    fn get(&self) -> Settings;
    /// Values outside their limits are moved to the nearest limit.
    fn set(&self, settings: Settings);
}

/// Where the texts of the settings are kept.
pub trait SettingStorage: Send + Sync {
    fn load(&self, name: &str) -> Option<String>;
    fn save(&self, name: &'static str, value: String);
}
