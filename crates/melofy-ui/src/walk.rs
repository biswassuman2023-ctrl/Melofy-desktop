//! A walk through the program with the keyboard only, for `--walk`. The keys go directly into the
//! window, so the test needs neither the focus of Windows nor a free keyboard.

use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Duration;

use melofy_api::AlbumView;
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, SharedString, Timer};

use crate::app::App;
use crate::collection::Page;

enum Step {
    /// Keys to hold, and the key itself.
    Key(&'static [Key], SharedString),
    Check(&'static str, Box<dyn Fn(&App) -> bool>),
    /// Remembers the place in the list for the next `Same`.
    Remember,
    Same(&'static str),
}

fn key(key: Key) -> Step {
    Step::Key(&[], key.into())
}

fn with(held: &'static [Key], text: impl Into<SharedString>) -> Step {
    Step::Key(held, text.into())
}

fn check(what: &'static str, test: impl Fn(&App) -> bool + 'static) -> Step {
    Step::Check(what, Box::new(test))
}

fn cursor(app: &App) -> Option<usize> {
    app.collection.borrow().cursor
}

fn page(app: &App) -> Page {
    app.collection.borrow().page
}

fn steps() -> VecDeque<Step> {
    const CONTROL: &[Key] = &[Key::Control];
    const SHIFT: &[Key] = &[Key::Shift];
    const ALT: &[Key] = &[Key::Alt];
    let typed = |text: &str| text.chars().map(|c| with(&[], c.to_string())).collect::<Vec<_>>();
    let mut all = vec![
        key(Key::DownArrow),
        key(Key::DownArrow),
        key(Key::DownArrow),
        check("arrows move the cursor", |app| cursor(app).is_some_and(|at| at >= 2)),
        with(SHIFT, Key::DownArrow),
        with(SHIFT, Key::DownArrow),
        check("Shift with arrows chooses three albums", |app| app.ui().get_chosen() == 3),
        key(Key::Escape),
        check("Esc clears the choice", |app| app.ui().get_chosen() == 0),
        key(Key::RightArrow),
        check("Right opens the album", |app| app.collection.borrow().opened.is_some()),
        key(Key::Return),
        check("Enter plays it", |app| {
            app.playing_album() == app.collection.borrow().opened.as_ref().map(|opened| opened.album)
        }),
        with(CONTROL, "2"),
        check("Ctrl+2 shows the songs", |app| page(app) == Page::Songs),
        key(Key::DownArrow),
        key(Key::End),
        check("End goes to the last song", |app| cursor(app) == Some(app.collection.borrow().ids.len() - 1)),
        Step::Remember,
        with(CONTROL, "3"),
        key(Key::DownArrow),
        key(Key::Return),
        check("Enter opens an artist", |app| matches!(page(app), Page::Artist(_))),
        with(ALT, Key::LeftArrow),
        check("Alt+Left returns to the artists", |app| page(app) == Page::Artists),
        with(ALT, Key::LeftArrow),
        Step::Same("Alt+Left returns to the same place among the songs"),
        with(ALT, Key::LeftArrow),
        check("and to the album that was open", |app| {
            page(app) == Page::Albums && app.collection.borrow().opened.is_some()
        }),
        with(CONTROL, "k"),
    ];
    all.extend(typed("low"));
    all.extend([
        check("the search finds music", |app| {
            app.ui().get_searching() && slint::Model::row_count(&app.ui().get_found()) > 5
        }),
        key(Key::DownArrow),
        check("arrows move in the results", |app| app.ui().get_found_cursor() == 2),
        key(Key::Escape),
        check("Esc closes the search", |app| !app.ui().get_searching()),
        with(CONTROL, "k"),
    ]);
    all.extend(typed("settings"));
    all.extend([
        key(Key::Return),
        check("a command of the search opens the settings", |app| page(app) == Page::Settings),
        with(CONTROL, "f"),
    ]);
    all.extend(typed("spines"));
    all.extend([
        check("a setting is found by its words", |app| {
            slint::Model::iter(&app.ui().get_settings()).filter(|line| line.kind != 0).count() == 1
        }),
        key(Key::Tab),
        key(Key::Tab),
        key(Key::Space),
        check("Tab and Space change it", |app| app.settings.borrow().album_view == AlbumView::Covers),
        with(CONTROL, "1"),
        key(Key::DownArrow),
        key(Key::Home),
        key(Key::RightArrow),
        key(Key::DownArrow),
        check("arrows move in the grid of covers", |app| {
            cursor(app) == Some(1 + app.collection.borrow().geometry.columns)
        }),
        with(SHIFT, Key::Return),
        check("Shift+Enter opens an album below its row", |app| app.collection.borrow().opened.is_some()),
        with(CONTROL, "a"),
        check("Ctrl+A chooses everything", |app| app.ui().get_chosen() as usize == app.collection.borrow().ids.len()),
        key(Key::Escape),
        with(SHIFT, Key::F10),
        check("the menu opens at the cursor", |app| app.ui().get_menu_open()),
        key(Key::Escape),
        check("and closes", |app| !app.ui().get_menu_open()),
        key(Key::F11),
        check("F11 opens the full Stage", |app| app.ui().get_full()),
        key(Key::Escape),
        check("Esc leaves it", |app| !app.ui().get_full()),
    ]);
    all.into()
}

/// Prints one line for each check, and at the end how many failed.
pub fn start(app: &Rc<App>, done: impl FnOnce() + 'static) {
    next(app, steps(), None, 0, done);
}

fn next(
    app: &Rc<App>,
    mut steps: VecDeque<Step>,
    mut place: Option<(Page, f32, Option<usize>)>,
    mut failed: u32,
    done: impl FnOnce() + 'static,
) {
    let here = |app: &App| {
        let state = app.collection.borrow();
        (state.page, state.scroll, state.cursor)
    };
    let ui = app.ui();
    let titles: Vec<_> = slint::Model::iter(&ui.get_settings()).map(|line| line.title).collect();
    let seen = format!(
        "{:?} remembered {place:?} query {:?} full {} queue {} menu {} searching {} chosen {} {titles:?}",
        here(app),
        ui.get_setting_query(),
        ui.get_full(),
        ui.get_queue_open(),
        ui.get_menu_open(),
        ui.get_searching(),
        ui.get_chosen()
    );
    let mut say = |what: &str, good: bool| {
        println!("{} {what}", if good { "ok    " } else { "FAILED" });
        failed += u32::from(!good);
        if !good {
            println!("       saw: {seen}");
        }
    };
    // The worker answers a search in its own time.
    let mut wait = 60;
    match steps.pop_front() {
        None => {
            println!("walk={}", if failed == 0 { "ok".into() } else { format!("{failed} failed") });
            return done();
        }
        Some(Step::Key(held, text)) => {
            let window = app.window.window();
            let held: Vec<SharedString> = held.iter().map(|key| (*key).into()).collect();
            held.iter().for_each(|key| window.dispatch_event(WindowEvent::KeyPressed { text: key.clone() }));
            window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
            window.dispatch_event(WindowEvent::KeyReleased { text });
            held.iter().for_each(|key| window.dispatch_event(WindowEvent::KeyReleased { text: key.clone() }));
            if matches!(steps.front(), Some(Step::Check(..) | Step::Same(_))) {
                wait = 450;
            }
        }
        Some(Step::Check(what, test)) => say(what, test(app)),
        Some(Step::Remember) => place = Some(here(app)),
        Some(Step::Same(what)) => say(what, place == Some(here(app))),
    }
    let app = app.clone();
    Timer::single_shot(Duration::from_millis(wait), move || next(&app, steps, place, failed, done));
}
