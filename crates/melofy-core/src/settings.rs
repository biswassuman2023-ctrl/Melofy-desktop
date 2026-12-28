//! The settings: one entry with name, version and limits for each value.
//!
//! A value is stored as "version|text". A text without a version is from version 1. A value from a
//! newer Melofy, or one that makes no sense, counts as not set; it is replaced only when the user
//! changes that setting here.

use std::sync::{Arc, Mutex, PoisonError};

use melofy_api::{Appearance, MenuPlace, Motion, Preferences, SettingStorage, Settings, Side, SongColumns, Sort};

struct Entry {
    name: &'static str,
    version: u32,
    read: fn(&mut Settings, &str) -> Option<()>,
    write: fn(&Settings) -> String,
}

const ENTRIES: [Entry; 10] = [
    Entry {
        name: "appearance",
        version: 1,
        read: |s, text| pick(&APPEARANCES, text).map(|value| s.appearance = value),
        write: |s| name(&APPEARANCES, s.appearance),
    },
    Entry {
        name: "motion",
        version: 1,
        read: |s, text| pick(&MOTIONS, text).map(|value| s.motion = value),
        write: |s| name(&MOTIONS, s.motion),
    },
    Entry {
        name: "menu",
        version: 1,
        read: |s, text| pick(&MENUS, text).map(|value| s.menu = value),
        write: |s| name(&MENUS, s.menu),
    },
    Entry {
        name: "album order",
        version: 1,
        read: |s, text| pick(&SORTS, text).map(|value| s.album_sort = value),
        write: |s| name(&SORTS, s.album_sort),
    },
    Entry {
        name: "song order",
        version: 1,
        read: |s, text| pick(&SORTS, text).map(|value| s.song_sort = value),
        write: |s| name(&SORTS, s.song_sort),
    },
    Entry {
        name: "song columns",
        version: 1,
        read: |s, text| columns(text).map(|value| s.song_columns = value),
        write: |s| {
            let c = s.song_columns;
            let all = [(c.number, "number"), (c.album, "album"), (c.year, "year"), (c.time, "time")];
            all.iter().filter(|(on, _)| *on).map(|(_, name)| *name).collect::<Vec<_>>().join(" ")
        },
    },
    Entry {
        name: "side panel",
        version: 1,
        read: |s, text| pick(&SIDES, text).map(|value| s.side = value),
        write: |s| name(&SIDES, s.side),
    },
    // The first Melofy kept this one already, without a version.
    Entry {
        name: "volume",
        version: 1,
        read: |s, text| number(text).map(|value| s.volume = value),
        write: |s| s.volume.to_string(),
    },
    Entry {
        name: "keep volume",
        version: 1,
        read: |s, text| pick(&[("yes", true), ("no", false)], text).map(|value| s.keep_volume = value),
        write: |s| name(&[("yes", true), ("no", false)], s.keep_volume),
    },
    Entry {
        name: "start volume",
        version: 1,
        read: |s, text| number(text).map(|value| s.start_volume = value),
        write: |s| s.start_volume.to_string(),
    },
];

const APPEARANCES: [(&str, Appearance); 3] =
    [("system", Appearance::System), ("dark", Appearance::Dark), ("light", Appearance::Light)];
const MOTIONS: [(&str, Motion); 3] = [("system", Motion::System), ("full", Motion::Full), ("less", Motion::Less)];
const MENUS: [(&str, MenuPlace); 2] = [("left", MenuPlace::Left), ("floating", MenuPlace::Floating)];
const SIDES: [(&str, Side); 3] = [("none", Side::None), ("lyrics", Side::Lyrics), ("queue", Side::Queue)];
const SORTS: [(&str, Sort); 4] =
    [("added", Sort::RecentlyAdded), ("title", Sort::Title), ("artist", Sort::Artist), ("year", Sort::Year)];

fn pick<T: Copy>(all: &[(&str, T)], text: &str) -> Option<T> {
    all.iter().find(|(name, _)| *name == text).map(|(_, value)| *value)
}

fn name<T: PartialEq>(all: &[(&str, T)], value: T) -> String {
    all.iter().find(|(_, known)| *known == value).map_or_else(String::new, |(name, _)| (*name).into())
}

fn number(text: &str) -> Option<f32> {
    text.parse().ok().filter(|value: &f32| value.is_finite())
}

fn columns(text: &str) -> Option<SongColumns> {
    let mut found = SongColumns { number: false, album: false, year: false, time: false };
    for word in text.split_whitespace() {
        match word {
            "number" => found.number = true,
            // A column of its own until version 0.2; now it stands below the title.
            "artist" => {}
            "album" => found.album = true,
            "year" => found.year = true,
            "time" => found.time = true,
            _ => return None,
        }
    }
    Some(found)
}

fn limited(mut settings: Settings) -> Settings {
    let part = |value: f32, instead: f32| if value.is_finite() { value.clamp(0.0, 1.0) } else { instead };
    settings.volume = part(settings.volume, 0.6);
    settings.start_volume = part(settings.start_volume, 0.6);
    settings
}

pub struct SettingsService {
    now: Mutex<Settings>,
    storage: Option<Arc<dyn SettingStorage>>,
}

impl SettingsService {
    pub fn new(storage: Arc<dyn SettingStorage>) -> Self {
        let mut settings = Settings::default();
        for entry in &ENTRIES {
            let Some(stored) = storage.load(entry.name) else { continue };
            let (version, text) = match stored.split_once('|') {
                Some((version, text)) => (version.parse().unwrap_or(u32::MAX), text),
                None => (1, &*stored),
            };
            if version <= entry.version {
                // Something unreadable leaves the default in place.
                let _ = (entry.read)(&mut settings, text);
            }
        }
        Self { now: Mutex::new(limited(settings)), storage: Some(storage) }
    }

    /// For the demo and for tests: everything is forgotten at the end.
    pub fn temporary() -> Self {
        Self { now: Mutex::default(), storage: None }
    }
}

impl Preferences for SettingsService {
    fn get(&self) -> Settings {
        self.now.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn set(&self, settings: Settings) {
        let new = limited(settings);
        let mut now = self.now.lock().unwrap_or_else(PoisonError::into_inner);
        let old = std::mem::replace(&mut *now, new.clone());
        let Some(storage) = &self.storage else { return };
        for entry in &ENTRIES {
            let text = (entry.write)(&new);
            if text != (entry.write)(&old) {
                storage.save(entry.name, format!("{}|{text}", entry.version));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Drawer(Mutex<HashMap<String, String>>);

    impl Drawer {
        fn with(all: &[(&str, &str)]) -> Arc<Self> {
            Arc::new(Self(Mutex::new(all.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect())))
        }
        fn at(&self, name: &str) -> Option<String> {
            self.0.lock().unwrap().get(name).cloned()
        }
    }

    impl SettingStorage for Drawer {
        fn load(&self, name: &str) -> Option<String> {
            self.at(name)
        }
        fn save(&self, name: &'static str, value: String) {
            self.0.lock().unwrap().insert(name.into(), value);
        }
    }

    #[test]
    fn everything_comes_back() {
        let drawer = Drawer::with(&[]);
        let all = Settings {
            appearance: Appearance::Dark,
            motion: Motion::Less,
            menu: MenuPlace::Floating,
            side: Side::Lyrics,
            album_sort: Sort::Year,
            song_sort: Sort::Artist,
            song_columns: SongColumns { number: false, album: false, year: true, time: false },
            volume: 0.35,
            keep_volume: false,
            start_volume: 0.2,
        };
        SettingsService::new(drawer.clone()).set(all.clone());
        assert_eq!(SettingsService::new(drawer).get(), all);
    }

    #[test]
    fn the_volume_of_the_first_melofy_is_known() {
        assert_eq!(SettingsService::new(Drawer::with(&[("volume", "0.25")])).get().volume, 0.25);
    }

    #[test]
    fn nonsense_and_the_future_count_as_not_set() {
        let stored =
            [("appearance", "1|purple"), ("motion", "2|less"), ("volume", "1|NaN"), ("song columns", "x|time")];
        let drawer = Drawer::with(&stored);
        let service = SettingsService::new(drawer.clone());
        assert_eq!(service.get(), Settings::default());
        // Another setting changes: the newer value stays as it is.
        service.set(Settings { appearance: Appearance::Dark, ..service.get() });
        assert_eq!(
            (drawer.at("motion").unwrap(), drawer.at("appearance").unwrap()),
            ("2|less".into(), "1|dark".into())
        );
    }

    #[test]
    fn values_stay_within_their_limits() {
        let service = SettingsService::temporary();
        service.set(Settings { volume: 7.0, start_volume: f32::NAN, ..Settings::default() });
        let now = service.get();
        assert_eq!((now.volume, now.start_volume), (1.0, 0.6));
    }
}
