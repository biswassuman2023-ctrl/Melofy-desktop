//! Settings: what they do to the window, and the page that shows them.

use std::rc::Rc;

use melofy_api::{Appearance, MenuPlace, Motion, Settings};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

use crate::app::App;
use crate::collection::Page;
use crate::menus::Action;
use crate::search::fits;
use crate::{SettingLine, Tokens, Ui, music};

const NARROW: f32 = 592.0;
const HEADING: f32 = 64.0;

impl App {
    pub fn wire_settings(self: &Rc<Self>, ui: &Ui) {
        ui.set_version(env!("CARGO_PKG_VERSION").into());
        ui.on_setting_edited(self.on(|app, _: SharedString| app.show_settings()));
        let choose = self.on(|app, (id, at): (SharedString, i32)| {
            app.change(|s| match (&*id, at) {
                ("colours", at) => {
                    s.appearance = [Appearance::Light, Appearance::Dark, Appearance::System][at as usize % 3]
                }
                ("menu", at) => s.menu = [MenuPlace::Left, MenuPlace::Floating][at as usize % 2],
                ("movement", at) => s.motion = [Motion::System, Motion::Full, Motion::Less][at as usize % 3],
                ("volume", at) => s.keep_volume = at == 0,
                _ => {}
            });
        });
        ui.on_setting_choose(move |id, at| choose((id, at)));
        ui.on_setting_switch(|_| {});
        let slide = self.on(|app, (id, value): (SharedString, f32)| {
            if id == "start volume" {
                app.change(|s| s.start_volume = value);
            }
        });
        ui.on_setting_slide(move |id, value| slide((id, value)));
        ui.on_setting_act(self.on(|app, id: SharedString| match &*id {
            "add folder" => app.choose_folder(),
            "look" => app.act(Action::Rescan),
            folder => {
                if let Some(number) = folder.strip_prefix("folder ").and_then(|number| number.parse().ok()) {
                    app.forget_folder(number);
                }
            }
        }));
    }

    /// Changes a setting, stores it and shows its effect.
    pub fn change(self: &Rc<Self>, change: impl FnOnce(&mut Settings)) {
        let mut new = self.settings.borrow().clone();
        change(&mut new);
        self.preferences.set(new);
        let new = self.preferences.get();
        let old = self.settings.replace(new.clone());
        self.settings_changed();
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
        self.go(Page::Settings);
        self.show_settings();
        let line = self.setting_model.iter().find(|line| line.kind == 0 && line.title == group);
        ui.set_settings_target(line.map_or(0.0, |line| line.y));
        ui.set_settings_serial(ui.get_settings_serial() + 1);
    }

    pub fn show_settings(&self) {
        let ui = self.ui();
        let state = self.collection.borrow();
        if state.page != Page::Settings {
            return;
        }
        let width = state.view.0.min(760.0);
        drop(state);
        let settings = self.settings.borrow().clone();
        let typed = ui.get_setting_query();
        let list = self.setting_lines(&settings);

        // A heading appears with the first line below it that fits.
        let (mut lines, mut heading, mut y): (Vec<SettingLine>, Option<SettingLine>, f32) = (Vec::new(), None, 0.0);
        for (line, also) in list {
            if line.kind == 0 {
                heading = Some(line);
                continue;
            }
            let group = heading.as_ref().or(lines.iter().rev().find(|l| l.kind == 0)).map_or("", |l| &l.title);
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
        renew(&self.setting_model, lines);
        ui.set_settings(ModelRc::from(self.setting_model.clone()));
    }

    /// Every line with words that find it as well. Later phases add their groups here.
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
        let mut lines = vec![
            (heading("Appearance"), ""),
            (
                choice(
                    "colours",
                    "Colours",
                    "The glass takes its colours from the cover that plays.",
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
        ];
        if let Some(status) = self.status() {
            lines.push((heading("Music folders"), ""));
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
                lines.push((line, "library"));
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
        lines.push((heading("Sound"), ""));
        lines.push((
            choice(
                "volume",
                "Volume at the start",
                "",
                &["As last time", "Always the same"],
                usize::from(!s.keep_volume),
            ),
            "loud",
        ));
        if !s.keep_volume {
            let line = SettingLine {
                kind: 3,
                id: "start volume".into(),
                title: "Start with".into(),
                value: s.start_volume,
                value_text: slint::format!("{} %", (s.start_volume * 100.0).round()),
                ..blank()
            };
            lines.push((line, "volume loud"));
        }
        lines.push((heading("About"), ""));
        lines.push((SettingLine { kind: 6, title: "Melofy".into(), ..blank() }, "version licence slint help"));
        lines
    }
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
