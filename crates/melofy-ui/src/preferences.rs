//! Settings: what they do to the window, and the page that shows them.

use std::rc::Rc;

use melofy_api::{Appearance, BAND_RANGE, BANDS, BLENDS, Between, MenuPlace, Motion, Settings, StartPage, Theme};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

use crate::account::field;
use crate::app::{App, post};
use crate::backdrop;
use crate::collection::Page;
use crate::desk::{RATES, SIZES, nearest};
use crate::menus::Action;
use crate::search::fits;
use crate::{SettingLine, Tokens, Ui, music};

const NARROW: f32 = 592.0;
const HEADING: f32 = 64.0;

/// The parts of the settings, one of which is open. Each is also a heading while something is
/// searched.
const GROUPS: [&str; 12] = [
    "Account",
    "Appearance",
    "Playback",
    "Lyrics",
    "Sound",
    "Equaliser",
    "Together",
    "Connections",
    "Windows",
    "Folders",
    "Keyboard",
    "About",
];

const THEMES: [(&str, Theme); 8] = [
    ("Cover", Theme::Cover),
    ("Rose", Theme::Rose),
    ("Sunset", Theme::Sunset),
    ("Forest", Theme::Forest),
    ("Ocean", Theme::Ocean),
    ("Violet", Theme::Violet),
    ("Graphite", Theme::Graphite),
    ("Your own", Theme::Own),
];

/// Sizes of the lyrics.
const LYRICS: [f32; 3] = [0.8, 1.0, 1.25];
/// The slider for the time of all lyrics goes this many seconds to each side.
const LATER: f32 = 2.0;

/// Well-known shapes of the equaliser, in decibels from the deepest band to the highest.
const SHAPES: [(&str, [f32; BANDS]); 10] = [
    ("Flat", [0.0; BANDS]),
    ("Bass", [6.0, 5.0, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Less bass", [-6.0, -5.0, -4.0, -2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Treble", [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 4.0, 5.0, 6.0]),
    ("Voice", [-3.0, -2.0, -1.0, 1.0, 3.0, 4.0, 3.0, 2.0, 0.0, -1.0]),
    ("Rock", [4.0, 3.0, 2.0, 0.0, -1.0, -1.0, 1.0, 2.0, 3.0, 4.0]),
    ("Pop", [-1.0, 0.0, 2.0, 3.0, 3.0, 2.0, 0.0, -1.0, -1.0, -1.0]),
    ("Electronic", [5.0, 4.0, 1.0, 0.0, -2.0, 1.0, 0.0, 1.0, 4.0, 5.0]),
    ("Classical", [3.0, 2.0, 1.0, 1.0, -1.0, -1.0, 0.0, 1.0, 2.0, 3.0]),
    ("Jazz", [2.0, 2.0, 1.0, 2.0, -2.0, -2.0, 0.0, 1.0, 3.0, 4.0]),
];

const KEYS: [(&str, &str); 24] = [
    ("Search", "Ctrl+K"),
    ("Search, from any list", "Just type"),
    ("Play or pause", "Space"),
    ("Next song", "Ctrl+→"),
    ("Previous song", "Ctrl+←"),
    ("Five seconds back or on, in the full player", "← →"),
    ("Albums, songs, artists, playlists, home", "Ctrl+1 to 5"),
    ("Settings", "Ctrl+,"),
    ("Up next", "Ctrl+J"),
    ("Lyrics", "Ctrl+L"),
    ("Full player", "F11"),
    ("Mini player", "Ctrl+Shift+M"),
    ("Back", "Alt+←"),
    ("Close what is open", "Esc"),
    ("Play, or open", "Enter"),
    ("Open an album in its place", "Shift+Enter"),
    ("Choose several", "Shift+arrows"),
    ("Choose everything", "Ctrl+A"),
    ("Options of a row", "Shift+F10"),
    ("Larger", "Ctrl++"),
    ("Smaller", "Ctrl+-"),
    ("Usual size", "Ctrl+0"),
    ("Find a setting", "Ctrl+F"),
    ("This list", "F1"),
];

impl App {
    pub fn wire_settings(self: &Rc<Self>, ui: &Ui) {
        ui.set_version(env!("CARGO_PKG_VERSION").into());
        ui.on_setting_edited(self.on(|app, _: SharedString| {
            app.ui().set_setting_held(SharedString::new());
            app.show_settings();
        }));
        ui.set_setting_groups(names(&GROUPS));
        ui.set_bands(ModelRc::from(self.bands.clone()));
        ui.set_shapes(names(&SHAPES.map(|(name, _)| name)));
        ui.on_setting_show(self.on(|app, at: i32| {
            app.open_setting(GROUPS[at.clamp(0, GROUPS.len() as i32 - 1) as usize]);
            app.turn_page();
        }));
        let band = self.on(|app, (at, value): (i32, f32)| {
            // Whole decibels: the ear hears no less, and each step is stored.
            let value = (value * 2.0 * BAND_RANGE - BAND_RANGE).round();
            if app.settings.borrow().bands.get(at as usize).is_some_and(|old| *old != value) {
                app.change(|s| (s.bands[at as usize], s.equaliser) = (value, true));
            }
        });
        ui.on_band_moved(move |at, value| band((at, value)));
        ui.on_shape_picked(self.on(|app, at: i32| {
            if let Some((_, bands)) = SHAPES.get(at as usize) {
                app.change(|s| (s.bands, s.equaliser) = (*bands, true));
            }
        }));
        let choose = self.on(|app, (id, at): (SharedString, i32)| {
            app.change(|s| match (&*id, at) {
                ("colours", at) => {
                    s.appearance = [Appearance::Light, Appearance::Dark, Appearance::System][at as usize % 3]
                }
                ("theme", at) => {
                    s.theme = THEMES[at as usize % THEMES.len()].1;
                    if s.theme == Theme::Own && backdrop::own_colour(&s.own_colour).is_none() {
                        s.own_colour = "#3A7BD5".into();
                    }
                }
                ("mini", at) => s.mini_strip = at == 1,
                ("menu", at) => s.menu = [MenuPlace::Left, MenuPlace::Floating][at as usize % 2],
                ("movement", at) => s.motion = [Motion::System, Motion::Full, Motion::Less][at as usize % 3],
                ("volume", at) => s.keep_volume = at == 0,
                ("size", at) => s.zoom = SIZES[at as usize % SIZES.len()],
                ("lyric size", at) => s.lyric_size = LYRICS[at as usize % LYRICS.len()],
                ("speed", at) => s.speed = RATES[at as usize % RATES.len()],
                ("between", at) => s.between = [Between::Gapless, Between::Blend, Between::Pause][at as usize % 3],
                ("start page", at) => s.start_page = PAGES[at as usize % PAGES.len()],
                _ => {}
            });
        });
        ui.on_setting_choose(move |id, at| choose((id, at)));
        ui.on_setting_switch(self.on(|app, id: SharedString| {
            app.change(|s| {
                if let Some(value) = switch(s, &id) {
                    *value = !*value;
                }
            });
        }));
        let slide = self.on(|app, (id, value): (SharedString, f32)| {
            app.change(|s| match &*id {
                "start volume" => s.start_volume = value,
                "lyric shift" => s.lyric_shift = ((value * 2.0 - 1.0) * LATER * 10.0).round() / 10.0,
                "blend" => s.blend_seconds = (BLENDS.start() + value * (BLENDS.end() - BLENDS.start())).round(),
                // A little beside the middle is meant to be the middle.
                "balance" if (value - 0.5).abs() < 0.04 => s.balance = 0.0,
                "balance" => s.balance = value * 2.0 - 1.0,
                _ => {}
            });
        });
        ui.on_setting_slide(move |id, value| slide((id, value)));
        let typed = self.on(|app, (id, text): (SharedString, SharedString)| match &*id {
            "own colour" => app.change(|s| s.own_colour = text.into()),
            "discord id" => app.change(|s| s.discord_application = text.into()),
            "together name" => app.change(|s| s.together_name = text.into()),
            "together server" => app.change(|s| s.together_server = text.into()),
            _ => drop(app.typed.borrow_mut().insert(id.into(), text.into())),
        });
        ui.on_setting_typed(move |id, text| typed((id, text)));
        ui.on_setting_act(self.on(|app, id: SharedString| {
            app.ui().set_setting_held(id.clone());
            app.setting_act(&id);
        }));
    }

    fn setting_act(self: &Rc<Self>, id: &str) {
        let app = self;
        match id {
            id if app.account_act(id) || app.extras_act(id) || app.update_act(id) => {}
            "add folder" => app.choose_folder(),
            "look" => app.act(Action::Rescan),
            "device" => app.change(|s| s.device = None),
            device if device.starts_with("device ") => {
                let number = device["device ".len()..].parse::<usize>().ok();
                let found = number.and_then(|number| app.outputs.borrow().get(number).cloned());
                if found.is_some() {
                    app.change(|s| s.device = found);
                }
            }
            folder => {
                if let Some(number) = folder.strip_prefix("folder ").and_then(|number| number.parse().ok()) {
                    app.forget_folder(number);
                }
            }
        }
    }

    /// Changes a setting, stores it and shows its effect.
    pub fn change(self: &Rc<Self>, change: impl FnOnce(&mut Settings)) {
        let mut new = self.settings.borrow().clone();
        change(&mut new);
        self.preferences.set(new);
        let new = self.preferences.get();
        let old = self.settings.replace(new.clone());
        self.settings_changed();
        self.pass_on(&old, &new);
        if old.album_sort != new.album_sort || old.song_sort != new.song_sort {
            self.load_list(false);
        } else if old.song_columns != new.song_columns {
            self.show_columns();
        }
        self.show_settings();
    }

    /// Hands the settings to the parts that use them.
    pub fn settings_changed(self: &Rc<Self>) {
        self.collection.borrow_mut().follow(&self.settings.borrow());
        self.apply_look();
        self.show_lyric_settings();
    }

    /// Colours, movement and the place of the menu. Asks Windows where the user leaves it to Windows.
    pub fn apply_look(self: &Rc<Self>) {
        let settings = self.settings.borrow().clone();
        let light = match self
            .options
            .light
            .map_or(settings.appearance, |l| if l { Appearance::Light } else { Appearance::Dark })
        {
            Appearance::System => crate::system_light(),
            Appearance::Dark => false,
            Appearance::Light => true,
        };
        if self.light() != light {
            self.window.global::<Tokens>().set_light(light);
            self.ask_small();
        }
        let reduced = self.options.reduced_motion.unwrap_or(match settings.motion {
            Motion::System => crate::system_reduced_motion(),
            Motion::Full => false,
            Motion::Less => true,
        });
        if self.reduced.get() != reduced {
            self.set_reduced(reduced);
        }
        self.ui().set_menu_floating(self.options.floating.unwrap_or(settings.menu == MenuPlace::Floating));
    }

    /// Opens the settings at one of their groups.
    pub fn open_setting(self: &Rc<Self>, group: &str) {
        let ui = self.ui();
        ui.set_setting_query(SharedString::new());
        self.setting_group.set(GROUPS.iter().position(|name| *name == group).unwrap_or(0));
        self.go(Page::Settings);
        self.show_settings();
        ui.set_settings_serial(ui.get_settings_serial() + 1);
        self.ask_outputs();
    }

    /// Headphones come and go, so they are asked for each time the settings open.
    pub fn ask_outputs(&self) {
        let player = self.player.clone();
        // Without the thread the list shows the usual output only.
        let _ = std::thread::Builder::new().name("melofy-outputs".into()).spawn(move || {
            let found = player.outputs();
            post(move |app| {
                app.outputs.replace(found);
                app.show_settings();
            });
        });
    }

    pub fn show_settings(&self) {
        let ui = self.ui();
        let state = self.collection.borrow();
        if state.page != Page::Settings {
            return ui.set_setting_held(SharedString::new());
        }
        let width = state.view.0.min(760.0);
        drop(state);
        let settings = self.settings.borrow().clone();
        self.show_themes(&settings);
        let typed = ui.get_setting_query();
        let all = !typed.trim().is_empty();
        let open = GROUPS[self.setting_group.get()];
        ui.set_setting_group(if all { -1 } else { self.setting_group.get() as i32 });
        ui.set_equaliser(settings.equaliser);
        for (at, band) in settings.bands.iter().enumerate() {
            let height = (band + BAND_RANGE) / (2.0 * BAND_RANGE);
            if self.bands.row_data(at) != Some(height) {
                self.bands.set_row_data(at, height);
            }
        }
        ui.set_shape(SHAPES.iter().position(|(_, bands)| *bands == settings.bands).map_or(-1, |at| at as i32));
        let list = self.setting_lines(&settings);

        // A heading appears with the first line below it that fits.
        let mut group = SharedString::new();
        let (mut lines, mut heading, mut y): (Vec<SettingLine>, Option<SettingLine>, f32) = (Vec::new(), None, 0.0);
        for (line, also) in list {
            if line.kind == 0 {
                group = line.title.clone();
                heading = all.then_some(line);
                continue;
            }
            if !all && group != open {
                continue;
            }
            if !fits(&typed, &format!("{} {} {group} {also}", line.title, line.note)) {
                continue;
            }
            if let Some(heading) = heading.take() {
                lines.push(SettingLine { y, height: HEADING, ..heading });
                y += HEADING;
            }
            let height = height(&line, width);
            lines.push(SettingLine { y, height, ..line });
            y += height;
        }
        ui.set_settings_height(y + 24.0);
        // The keyboard of a control that goes away returns to the window, or no key works any more.
        let held = ui.get_setting_held();
        let lost = !held.is_empty() && !lines.iter().any(|line| line.id == held);
        renew(&self.setting_model, lines);
        if lost {
            ui.set_setting_held(SharedString::new());
            self.window.invoke_focus_window();
        }
        ui.set_settings(ModelRc::from(self.setting_model.clone()));
    }

    /// The two ends of each background, for its picture in the settings.
    fn show_themes(&self, s: &Settings) {
        let colour = |part: [f32; 3]| {
            let [r, g, b] = part.map(|part| part as u8);
            slint::Color::from_rgb_u8(r, g, b)
        };
        let usual = backdrop::DAWN;
        let grounds = THEMES.map(|(_, theme)| backdrop::ground(theme, &s.own_colour).unwrap_or(usual));
        let tops = grounds.map(|ground| colour(ground[0][0])).to_vec();
        let feet = grounds.map(|ground| colour(ground[2][2])).to_vec();
        self.ui().set_theme_tops(ModelRc::new(VecModel::from(tops)));
        self.ui().set_theme_feet(ModelRc::new(VecModel::from(feet)));
    }

    /// Every line with words that find it as well.
    fn setting_lines(&self, s: &Settings) -> Vec<(SettingLine, &'static str)> {
        let blank = SettingLine::default;
        let heading = |title: &str| SettingLine { title: title.into(), ..blank() };
        let choice = |id: &str, title: &str, note: &str, options: &[&str], chosen: usize| SettingLine {
            kind: 1,
            id: id.into(),
            title: title.into(),
            note: note.into(),
            options: ModelRc::new(VecModel::from(options.iter().map(|o| SharedString::from(*o)).collect::<Vec<_>>())),
            chosen: chosen as i32,
            ..blank()
        };
        let action = |id: &str, title: &str, note: &str, action: &str| SettingLine {
            kind: 5,
            id: id.into(),
            title: title.into(),
            note: note.into(),
            action: action.into(),
            ..blank()
        };
        let switch = |id: &str, title: &str, note: &str, on: bool| SettingLine {
            kind: 2,
            id: id.into(),
            title: title.into(),
            note: note.into(),
            on,
            ..blank()
        };
        let slider = |id: &str, title: &str, value: f32, step: f32, text: String| SettingLine {
            kind: 3,
            id: id.into(),
            title: title.into(),
            value,
            step,
            value_text: text.into(),
            ..blank()
        };
        let mut lines = Vec::new();
        self.account_lines(s, &mut lines);
        lines.extend([
            (heading("Appearance"), ""),
            (
                choice(
                    "colours",
                    "Colours",
                    "Light or dark glass.",
                    &["Light", "Dark", "As Windows"],
                    match s.appearance {
                        Appearance::Light => 0,
                        Appearance::Dark => 1,
                        Appearance::System => 2,
                    },
                ),
                "theme mode day night",
            ),
            (
                SettingLine {
                    kind: 12,
                    id: "theme".into(),
                    title: "Theme".into(),
                    options: names(&THEMES.map(|(name, _)| name)),
                    chosen: THEMES.iter().position(|(_, theme)| *theme == s.theme).unwrap_or(0) as i32,
                    ..blank()
                },
                "themes colour color background accent look",
            ),
        ]);
        if s.theme == Theme::Own {
            let note = "Six signs, as in #3A7BD5.";
            let own = SettingLine {
                note: note.into(),
                value_text: s.own_colour.as_str().into(),
                ..field("own colour", "Your own colour", "#3A7BD5", false)
            };
            lines.push((own, "theme colour color hex"));
        }
        lines.extend([
            (
                choice(
                    "mini",
                    "Mini player",
                    "It opens with Ctrl+Shift+M and shows the words that are sung.",
                    &["Card", "Strip"],
                    usize::from(s.mini_strip),
                ),
                "compact small window strip",
            ),
            (
                choice(
                    "menu",
                    "Main menu",
                    "Signs at the left edge, or names floating at the top.",
                    &["Left", "Floating"],
                    s.menu as usize,
                ),
                "rail navigation place position",
            ),
            (
                choice(
                    "movement",
                    "Movement",
                    "Less turns slides and growing covers into short fades.",
                    &["As Windows", "Full", "Less"],
                    s.motion as usize,
                ),
                "motion animation",
            ),
            (
                choice(
                    "size",
                    "Size of everything",
                    "",
                    &["80 %", "90 %", "100 %", "110 %", "125 %", "150 %"],
                    nearest(&SIZES, s.zoom),
                ),
                "zoom larger smaller text scale",
            ),
            (heading("Playback"), ""),
            (
                choice(
                    "between",
                    "Between two songs",
                    "Songs of one album always follow each other without a gap.",
                    &["No gap", "Crossfade", "Short pause"],
                    match s.between {
                        Between::Gapless => 0,
                        Between::Blend => 1,
                        Between::Pause => 2,
                    },
                ),
                "gapless blend silence",
            ),
        ]);
        if s.between == Between::Blend {
            let value = (s.blend_seconds - BLENDS.start()) / (BLENDS.end() - BLENDS.start());
            let step = 1.0 / (BLENDS.end() - BLENDS.start());
            let text = format!("{} s", s.blend_seconds.round());
            lines.push((slider("blend", "Length of the crossfade", value, step, text), "blend seconds"));
        }
        lines.extend([
            (
                choice(
                    "speed",
                    "Speed",
                    "The pitch of the music stays the same.",
                    &["0.5×", "0.75×", "1×", "1.25×", "1.5×", "2×"],
                    nearest(&RATES, s.speed),
                ),
                "tempo fast slow",
            ),
            (
                switch("autoplay", "Go on with similar songs", "When the queue has ended.", s.autoplay),
                "autoplay radio endless",
            ),
            (
                switch("resume", "Continue where you stopped", "The queue and the place in the song.", s.resume),
                "restart remember start",
            ),
            (
                switch(
                    "silence",
                    "Skip silence at the end",
                    "The next song starts as soon as the music ends.",
                    s.skip_silence,
                ),
                "quiet trim",
            ),
            (switch("soft", "Soft pause", "The music fades out and in instead of breaking off.", s.soft_pause), "fade"),
            (
                switch(
                    "explicit",
                    "Hide explicit songs",
                    "In the search and in lists of YouTube Music.",
                    s.hide_explicit,
                ),
                "clean words children",
            ),
        ]);
        lines.push((heading("Lyrics"), ""));
        lines.push((
            switch(
                "online lyrics",
                "Look for lyrics on the internet",
                "Title and artist go to LRCLIB, an open collection of lyrics. Your own files come first.",
                s.online_lyrics,
            ),
            "words text karaoke online lrclib",
        ));
        lines.push((
            choice("lyric size", "Size of the words", "", &["Small", "Usual", "Large"], nearest(&LYRICS, s.lyric_size)),
            "lyrics text larger smaller",
        ));
        let later = (s.lyric_shift * 10.0).round() / 10.0;
        let text = match later {
            0.0 => "On time".into(),
            _ => format!("{:.1} s {}", later.abs(), if later < 0.0 { "earlier" } else { "later" }),
        };
        let place = ((later / LATER).clamp(-1.0, 1.0) + 1.0) / 2.0;
        lines
            .push((slider("lyric shift", "Time of all lyrics", place, 0.1 / (2.0 * LATER), text), "offset delay sync"));
        self.sound_lines(s, &mut lines);
        self.extras_lines(s, &mut lines);
        lines.push((heading("Windows"), ""));
        lines.push((
            choice(
                "start page",
                "Open Melofy with",
                "",
                &["Home", "Albums", "Songs", "Artists", "Playlists"],
                PAGES.iter().position(|page| *page == s.start_page).unwrap_or(0),
            ),
            "start page first",
        ));
        lines.push((
            switch(
                "tray",
                "Keep playing when the window is closed",
                "Melofy stays as an icon beside the clock.",
                s.tray,
            ),
            "tray background close notification",
        ));
        lines.push((
            switch("autostart", "Start with Windows", "Melofy waits as an icon beside the clock.", s.autostart),
            "autostart boot login tray",
        ));
        if let Some(status) = self.status() {
            lines.push((heading("Folders"), ""));
            for (number, folder) in status.folders.iter().enumerate() {
                let line = SettingLine {
                    kind: 4,
                    id: slint::format!("folder {}", number),
                    title: music::name(&folder.path).into(),
                    note: folder.path.display().to_string().into(),
                    on: folder.available,
                    action: "Forget".into(),
                    ..blank()
                };
                lines.push((line, "library music"));
            }
            lines.push((
                action("add folder", "Add a music folder", "Melofy only reads there and changes nothing.", "Choose"),
                "library import",
            ));
            if !status.folders.is_empty() {
                let note = if status.scan.is_some() { "Melofy is looking now." } else { "Also happens at each start." };
                lines.push((action("look", "Look for new songs", note, "Look now"), "library rescan update"));
            }
        }
        lines.push((heading("Keyboard"), ""));
        lines.extend(KEYS.map(|(what, keys)| {
            (SettingLine { kind: 10, title: what.into(), value_text: keys.into(), ..blank() }, "shortcut shortcuts")
        }));
        lines.push((heading("About"), ""));
        self.update_lines(s, &mut lines);
        lines.push((SettingLine { kind: 6, title: "Melofy".into(), ..blank() }, "version licence slint help"));
        lines
    }

    /// The groups about sound.
    fn sound_lines(&self, s: &Settings, lines: &mut Vec<(SettingLine, &'static str)>) {
        let line = |kind: i32, id: &str, title: &str, note: &str| SettingLine {
            kind,
            id: id.into(),
            title: title.into(),
            note: note.into(),
            ..SettingLine::default()
        };
        let slider = |id: &str, title: &str, value: f32, step: f32, text: String| SettingLine {
            value,
            step,
            value_text: text.into(),
            ..line(3, id, title, "")
        };
        lines.push((line(0, "", "Sound", ""), ""));
        let note = "Quiet songs become louder and loud ones quieter.";
        lines.push((
            SettingLine { on: s.same_loudness, ..line(2, "loudness", "Same loudness for all songs", note) },
            "volume normalise normalize level",
        ));
        lines.push((SettingLine { on: s.mono, ..line(2, "mono", "Mono", "Both sides play the same.") }, "one ear"));
        let place = (s.balance + 1.0) / 2.0;
        lines.push((slider("balance", "Left and right", place, 0.05, balance(s.balance)), "balance"));
        lines.push((
            SettingLine {
                options: names(&["As last time", "Always the same"]),
                chosen: i32::from(!s.keep_volume),
                ..line(1, "volume", "Volume at the start", "")
            },
            "loud",
        ));
        if !s.keep_volume {
            let percent = format!("{} %", (s.start_volume * 100.0).round());
            lines.push((slider("start volume", "Start with", s.start_volume, 0.05, percent), "volume loud"));
        }
        let words = "speakers headphones output device";
        let usual = SettingLine { on: s.device.is_none(), ..line(9, "device", "Same output as Windows", "") };
        lines.push((usual, words));
        let outputs = self.outputs.borrow();
        for (number, device) in outputs.iter().enumerate() {
            let on = s.device.as_ref().is_some_and(|chosen| chosen.id == device.id);
            lines.push((SettingLine { on, ..line(9, &format!("device {number}"), &device.name, "") }, words));
        }
        if let Some(away) = s.device.as_ref().filter(|chosen| outputs.iter().all(|device| device.id != chosen.id)) {
            let note = "Not connected. Until it is back, Windows chooses.";
            lines.push((SettingLine { on: true, ..line(9, "device away", &away.name, note) }, words));
        }
        lines.push((line(0, "", "Equaliser", ""), ""));
        let words = "equalizer bass treble preset";
        lines.push((SettingLine { on: s.equaliser, ..line(2, "equaliser", "Equaliser", "") }, words));
        lines.push((line(8, "bands", "Bands", ""), words));
    }
}

/// The switch with this name.
fn switch<'a>(s: &'a mut Settings, id: &str) -> Option<&'a mut bool> {
    Some(match id {
        "autoplay" => &mut s.autoplay,
        "resume" => &mut s.resume,
        "silence" => &mut s.skip_silence,
        "soft" => &mut s.soft_pause,
        "explicit" => &mut s.hide_explicit,
        "online lyrics" => &mut s.online_lyrics,
        "loudness" => &mut s.same_loudness,
        "mono" => &mut s.mono,
        "equaliser" => &mut s.equaliser,
        "history" => &mut s.keep_history,
        "discord" => &mut s.discord,
        "look for updates" => &mut s.look_for_updates,
        "tray" => &mut s.tray,
        "autostart" => &mut s.autostart,
        _ => return None,
    })
}

const PAGES: [StartPage; 5] =
    [StartPage::Home, StartPage::Albums, StartPage::Songs, StartPage::Artists, StartPage::Playlists];

fn names(list: &[&str]) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(list.iter().map(|name| SharedString::from(*name)).collect::<Vec<_>>()))
}

/// Where the sound goes when it is not in the middle.
fn balance(value: f32) -> String {
    let percent = (value.abs() * 100.0).round();
    if percent == 0.0 { "Middle".into() } else { format!("{percent} % {}", if value < 0.0 { "left" } else { "right" }) }
}

/// Lines that stay must keep their elements, or the control that was just used loses the focus.
fn renew(model: &VecModel<SettingLine>, lines: Vec<SettingLine>) {
    let same = |a: &SettingLine, b: &SettingLine| (a.kind, &a.id, &a.title) == (b.kind, &b.id, &b.title);
    let count = lines.len();
    for at in 0..count {
        let mut line = lines[at].clone();
        while let Some(old) = model.row_data(at) {
            if same(&old, &line) {
                // An equal list in a new place would build its buttons again.
                if old.options.iter().eq(line.options.iter()) {
                    line.options = old.options;
                }
                break;
            }
            if model.iter().skip(at).any(|old| same(&old, &line)) {
                model.remove(at);
            } else {
                model.insert(at, line.clone());
                break;
            }
        }
        if at < model.row_count() {
            model.set_row_data(at, line);
        } else {
            model.push(line);
        }
    }
    while model.row_count() > count {
        model.remove(count);
    }
}

/// A name, the lines of its explanation, and in a narrow window the control below them.
fn height(line: &SettingLine, width: f32) -> f32 {
    let narrow = width < NARROW;
    match line.kind {
        4 => 68.0,
        8 => 352.0,
        12 if width - 40.0 < 560.0 => 244.0,
        12 => 152.0,
        9 => 56.0,
        10 => 44.0,
        6 => 316.0,
        kind => {
            // The text face needs about 6 px per letter at 13 px. The numbers are those of
            // `SettingRow`: its space at the sides, and where the name and the note begin.
            let width = width - if narrow { 28.0 } else { 40.0 };
            let below = narrow && kind != 2;
            let room = if below { width } else { width * 0.5 - 16.0 };
            let rows = (line.note.chars().count() as f32 * 6.0 / room.max(100.0)).ceil();
            let text = if rows == 0.0 { 40.0 } else { 33.0 + rows * 18.0 };
            if below { text + 64.0 } else { (text + 20.0).max(66.0) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_stay_inside_the_range() {
        assert!(
            SHAPES.iter().all(|(_, bands)| bands.iter().all(|band| band.abs() <= BAND_RANGE && band.fract() == 0.0))
        );
        assert_eq!(balance(-0.3), "30 % left");
        assert_eq!(balance(0.0), "Middle");
    }

    #[test]
    fn lines_that_stay_keep_their_buttons() {
        let line = |id: &str, options: &[&str]| SettingLine {
            id: id.into(),
            options: ModelRc::new(VecModel::from(options.iter().map(|o| (*o).into()).collect::<Vec<SharedString>>())),
            ..SettingLine::default()
        };
        let ids = |model: &VecModel<SettingLine>| model.iter().map(|line| line.id.to_string()).collect::<String>();
        let model = VecModel::default();
        renew(&model, vec![line("a", &["x", "y"]), line("b", &["x"]), line("d", &[])]);
        let buttons = model.row_data(0).unwrap().options;
        renew(&model, vec![line("a", &["x", "y"]), line("b", &["z"]), line("c", &[]), line("d", &[])]);
        assert_eq!(ids(&model), "abcd");
        assert!(model.row_data(0).unwrap().options == buttons);
        assert_eq!(model.row_data(1).unwrap().options.row_data(0).unwrap(), "z");
        renew(&model, vec![line("d", &[])]);
        assert_eq!(ids(&model), "d");
    }
}
