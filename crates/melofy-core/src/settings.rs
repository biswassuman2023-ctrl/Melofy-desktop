//! The settings: one entry with name, version and limits for each value.
//!
//! A value is stored as "version|text". A text without a version is from version 1. A value from a
//! newer Melofy, or one that makes no sense, counts as not set; it is replaced only when the user
//! changes that setting here.

use std::sync::{Arc, Mutex, PoisonError};

use melofy_api::{
    Appearance, BAND_RANGE, BLENDS, Between, LYRIC_SHIFTS, LYRIC_SIZES, MenuPlace, Motion, OutputDevice, Preferences,
    SPEEDS, SettingStorage, Settings, Side, SongColumns, Sort, StartPage, Theme, ZOOMS,
};

struct Entry {
    name: &'static str,
    version: u32,
    read: fn(&mut Settings, &str) -> Option<()>,
    write: fn(&Settings) -> String,
}

/// An entry for something that is on or off.
macro_rules! switch {
    ($name:literal, $field:ident) => {
        Entry {
            name: $name,
            version: 1,
            read: |s, text| pick(&YES_NO, text).map(|value| s.$field = value),
            write: |s| name(&YES_NO, s.$field),
        }
    };
}

/// An entry for a number.
macro_rules! amount {
    ($name:literal, $field:ident) => {
        Entry {
            name: $name,
            version: 1,
            read: |s, text| number(text).map(|value| s.$field = value),
            write: |s| s.$field.to_string(),
        }
    };
}

/// An entry for a text in one line.
macro_rules! line {
    ($name:literal, $field:ident) => {
        Entry {
            name: $name,
            version: 1,
            read: |s, text| {
                s.$field = text.into();
                Some(())
            },
            write: |s| s.$field.clone(),
        }
    };
}

const ENTRIES: [Entry; 44] = [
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
    amount!("volume", volume),
    switch!("keep volume", keep_volume),
    amount!("start volume", start_volume),
    switch!("equaliser", equaliser),
    Entry {
        name: "bands",
        version: 1,
        read: |s, text| {
            let all: Option<Vec<f32>> = text.split(' ').map(number).collect();
            all.and_then(|all| all.try_into().ok()).map(|bands| s.bands = bands)
        },
        write: |s| s.bands.map(|band| band.to_string()).join(" "),
    },
    switch!("same loudness", same_loudness),
    switch!("mono", mono),
    amount!("balance", balance),
    Entry {
        name: "device",
        version: 1,
        read: |s, text| {
            let device = text.split_once('\t').map(|(id, name)| OutputDevice { id: id.into(), name: name.into() });
            s.device = device;
            Some(())
        },
        write: |s| s.device.as_ref().map_or_else(String::new, |device| format!("{}\t{}", device.id, device.name)),
    },
    Entry {
        name: "between songs",
        version: 1,
        read: |s, text| pick(&BETWEEN, text).map(|value| s.between = value),
        write: |s| name(&BETWEEN, s.between),
    },
    amount!("blend seconds", blend_seconds),
    amount!("speed", speed),
    switch!("skip silence", skip_silence),
    switch!("soft pause", soft_pause),
    switch!("autoplay", autoplay),
    switch!("resume", resume),
    switch!("hide explicit", hide_explicit),
    switch!("online lyrics", online_lyrics),
    amount!("lyric size", lyric_size),
    amount!("lyric shift", lyric_shift),
    Entry {
        name: "lyric shifts",
        version: 1,
        read: |s, text| {
            let one = |line: &str| line.split_once(' ').and_then(|(ms, name)| Some((name.into(), ms.parse().ok()?)));
            s.lyric_shifts = text.lines().filter_map(one).collect();
            Some(())
        },
        write: |s| s.lyric_shifts.iter().map(|(name, ms)| format!("{ms} {name}")).collect::<Vec<_>>().join("\n"),
    },
    Entry {
        name: "played last",
        version: 1,
        read: |s, text| {
            s.recent = text.lines().map(Into::into).collect();
            Some(())
        },
        write: |s| s.recent.join("\n"),
    },
    switch!("keep history", keep_history),
    switch!("look for updates", look_for_updates),
    switch!("discord", discord),
    line!("discord application", discord_application),
    line!("together name", together_name),
    line!("together server", together_server),
    Entry {
        name: "theme",
        version: 1,
        read: |s, text| pick(&THEMES, text).map(|value| s.theme = value),
        write: |s| name(&THEMES, s.theme),
    },
    line!("own colour", own_colour),
    switch!("mini strip", mini_strip),
    switch!("mini on top", mini_on_top),
    Entry {
        name: "mini place",
        version: 1,
        read: |s, text| {
            let place = text.split_once(' ').and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?)));
            s.mini_place = place;
            Some(())
        },
        write: |s| s.mini_place.map_or_else(String::new, |(x, y)| format!("{x} {y}")),
    },
    switch!("tray", tray),
    switch!("start with windows", autostart),
    Entry {
        name: "start page",
        version: 1,
        read: |s, text| pick(&PAGES, text).map(|value| s.start_page = value),
        write: |s| name(&PAGES, s.start_page),
    },
    amount!("zoom", zoom),
];

const YES_NO: [(&str, bool); 2] = [("yes", true), ("no", false)];
const BETWEEN: [(&str, Between); 3] =
    [("gapless", Between::Gapless), ("blend", Between::Blend), ("pause", Between::Pause)];
const PAGES: [(&str, StartPage); 5] = [
    ("home", StartPage::Home),
    ("albums", StartPage::Albums),
    ("songs", StartPage::Songs),
    ("artists", StartPage::Artists),
    ("playlists", StartPage::Playlists),
];
const THEMES: [(&str, Theme); 8] = [
    ("cover", Theme::Cover),
    ("rose", Theme::Rose),
    ("sunset", Theme::Sunset),
    ("forest", Theme::Forest),
    ("ocean", Theme::Ocean),
    ("violet", Theme::Violet),
    ("graphite", Theme::Graphite),
    ("own", Theme::Own),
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

/// Songs whose lyrics keep their own time. The oldest are forgotten first.
const MOST_SHIFTS: usize = 300;
const MOST_RECENT: usize = 12;

fn limited(mut settings: Settings) -> Settings {
    let usual = Settings::default();
    let within = |value: &mut f32, limits: &std::ops::RangeInclusive<f32>, usual: f32| {
        *value = if value.is_finite() { value.clamp(*limits.start(), *limits.end()) } else { usual };
    };
    within(&mut settings.volume, &(0.0..=1.0), usual.volume);
    within(&mut settings.start_volume, &(0.0..=1.0), usual.start_volume);
    settings.bands.iter_mut().for_each(|band| within(band, &(-BAND_RANGE..=BAND_RANGE), 0.0));
    within(&mut settings.balance, &(-1.0..=1.0), usual.balance);
    within(&mut settings.blend_seconds, &BLENDS, usual.blend_seconds);
    within(&mut settings.speed, &SPEEDS, usual.speed);
    within(&mut settings.zoom, &ZOOMS, usual.zoom);
    within(&mut settings.lyric_size, &LYRIC_SIZES, usual.lyric_size);
    within(&mut settings.lyric_shift, &LYRIC_SHIFTS, usual.lyric_shift);
    let most = (LYRIC_SHIFTS.end() * 1000.0) as i32;
    settings.lyric_shifts.iter_mut().for_each(|(_, ms)| *ms = (*ms).clamp(-most, most));
    let old = settings.lyric_shifts.len().saturating_sub(MOST_SHIFTS);
    settings.lyric_shifts.drain(..old);
    settings.recent.truncate(MOST_RECENT);
    let texts = [
        &mut settings.discord_application,
        &mut settings.together_name,
        &mut settings.together_server,
        &mut settings.own_colour,
    ];
    for text in texts {
        *text = text.chars().filter(|c| !c.is_control()).take(200).collect();
    }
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
    use melofy_api::BANDS;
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
            equaliser: true,
            bands: std::array::from_fn(|i| i as f32 - 4.5),
            same_loudness: false,
            mono: true,
            balance: -0.25,
            device: Some(OutputDevice { id: "wasapi:{0.0.0}.{x}".into(), name: "Headphones | (USB)".into() }),
            between: Between::Blend,
            blend_seconds: 7.5,
            speed: 1.25,
            skip_silence: true,
            soft_pause: false,
            autoplay: false,
            resume: false,
            hide_explicit: true,
            online_lyrics: false,
            lyric_size: 1.25,
            lyric_shift: -0.3,
            lyric_shifts: vec![("song:a b".into(), -400), ("17".into(), 1200)],
            keep_history: false,
            look_for_updates: false,
            discord: true,
            discord_application: "123456789012345678".into(),
            together_name: "Dana".into(),
            together_server: "https://music.example".into(),
            theme: Theme::Own,
            own_colour: "#336699".into(),
            mini_strip: true,
            mini_on_top: false,
            mini_place: Some((-300, 40)),
            recent: vec!["song:a\tLow Tide\t".into(), "17".into()],
            tray: true,
            autostart: true,
            start_page: StartPage::Songs,
            zoom: 1.1,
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
        let bands = [90.0; BANDS];
        service.set(Settings {
            volume: 7.0,
            start_volume: f32::NAN,
            speed: 0.1,
            zoom: 9.0,
            bands,
            ..Settings::default()
        });
        let now = service.get();
        assert_eq!((now.volume, now.start_volume, now.speed, now.zoom), (1.0, 0.6, 0.5, 1.5));
        assert_eq!(now.bands, [BAND_RANGE; BANDS]);
        let shifts = (0..MOST_SHIFTS as i32 + 5).map(|n| (n.to_string(), n * 1000)).collect();
        service.set(Settings { lyric_shifts: shifts, ..now });
        let recent = (0..20).map(|n| n.to_string()).collect();
        service.set(Settings { recent, ..service.get() });
        assert_eq!(service.get().recent.len(), MOST_RECENT);
        let shifts = service.get().lyric_shifts;
        assert_eq!((shifts.len(), shifts[0].clone(), shifts[299].1), (MOST_SHIFTS, ("5".into(), 5000), 15_000));
    }
}
