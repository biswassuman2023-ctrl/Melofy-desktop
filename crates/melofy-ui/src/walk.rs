//! A walk through the program with the keyboard only, for `--walk`. The keys go directly into the
//! window, so the test needs neither the focus of Windows nor a free keyboard.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use melofy_api::{Command, MenuPlace, PlayState, Problem, Side};
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, SharedString, Timer};

use crate::app::App;
use crate::collection::Page;

enum Step {
    /// Keys to hold, and the key itself.
    Key(&'static [Key], SharedString),
    Check(&'static str, Box<dyn Fn(&App) -> bool>),
    /// Waits until this is true, as long as a slow connection may need.
    Until(&'static str, Box<dyn Fn(&App) -> bool>),
    Picture(PathBuf),
    Do(fn(&Rc<App>)),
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

fn rows(app: &App) -> usize {
    app.collection.borrow().ids.len()
}

fn playing(app: &App) -> bool {
    app.snapshot.borrow().state == PlayState::Playing
}

fn steps() -> VecDeque<Step> {
    const CONTROL: &[Key] = &[Key::Control];
    const SHIFT: &[Key] = &[Key::Shift];
    const ALT: &[Key] = &[Key::Alt];
    let typed = |text: &str| text.chars().map(|c| with(&[], c.to_string())).collect::<Vec<_>>();
    let mut all = vec![
        key(Key::DownArrow),
        key(Key::RightArrow),
        key(Key::DownArrow),
        check("arrows move in the grid of covers", |app| {
            cursor(app) == Some(1 + app.collection.borrow().geometry.columns)
        }),
        with(SHIFT, Key::DownArrow),
        check("Shift with arrows chooses albums", |app| {
            app.ui().get_chosen() as usize == 1 + app.collection.borrow().geometry.columns
        }),
        key(Key::Escape),
        check("Esc clears the choice", |app| app.ui().get_chosen() == 0),
        with(SHIFT, Key::Return),
        check("Shift+Enter opens an album below its row", |app| app.collection.borrow().opened.is_some()),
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
        check("arrows move in the results", |app| app.ui().get_found_cursor() >= 2),
        key(Key::Escape),
        check("Esc closes the search", |app| !app.ui().get_searching()),
        with(CONTROL, "k"),
    ]);
    all.extend(typed("settings"));
    all.extend([
        // The arrows would do it too, but how far depends on what is found.
        Step::Do(|app| {
            let line = slint::Model::iter(&app.ui().get_found()).position(|line| line.kind == 1);
            app.found_pick(line.map_or(-1, |at| at as i32), false);
        }),
        check("a command of the search opens the settings", |app| page(app) == Page::Settings),
        with(CONTROL, "f"),
    ]);
    all.extend(typed("menu"));
    all.extend([
        check("a setting is found by its words", |app| {
            slint::Model::iter(&app.ui().get_settings()).filter(|line| line.kind != 0).count() == 1
        }),
        key(Key::Tab),
        key(Key::Tab),
        key(Key::Space),
        check("Tab and Space change it", |app| app.settings.borrow().menu == MenuPlace::Floating),
        Step::Do(|app| {
            app.ui().set_setting_query("".into());
            app.open_setting("Appearance");
            app.ui().invoke_setting_choose("theme".into(), 7);
        }),
        check("a theme colours what is strong", |app| {
            let tokens = app.window.global::<crate::Tokens>();
            app.settings.borrow().theme == melofy_api::Theme::Own && tokens.get_accent_day() != tokens.get_ink_day()
        }),
        with(CONTROL, "f"),
    ]);
    all.extend(typed("own colour"));
    all.extend([key(Key::Tab), with(CONTROL, "a")]);
    all.extend(typed("#00ff00"));
    all.extend([
        check("a colour is typed without losing the field", |app| app.settings.borrow().own_colour == "#00ff00"),
        Step::Do(|app| app.ui().invoke_setting_choose("theme".into(), 0)),
        with(CONTROL, "1"),
        check("the keys still work when the field is gone", |app| page(app) != Page::Settings),
        check("the cover gives the colours again", |app| {
            let tokens = app.window.global::<crate::Tokens>();
            tokens.get_accent_day() == tokens.get_ink_day()
        }),
        Step::Do(|app| {
            app.set_compact(true);
            app.ui().invoke_setting_choose("mini".into(), 1);
        }),
        check("the mini player becomes a strip", |app| {
            let compact = app.compact.borrow();
            compact.as_ref().is_some_and(|compact| compact.global::<crate::Ui>().get_mini_strip())
        }),
        Step::Do(|app| app.set_compact(false)),
        check("and the window comes back", |app| app.compact.borrow().is_none()),
        with(CONTROL, "1"),
        key(Key::DownArrow),
        with(CONTROL, "a"),
        check("Ctrl+A chooses everything", |app| app.ui().get_chosen() as usize == app.collection.borrow().ids.len()),
        key(Key::Escape),
        with(SHIFT, Key::F10),
        check("the menu opens at the cursor", |app| app.ui().get_menu_open()),
        key(Key::Escape),
        check("and closes", |app| !app.ui().get_menu_open()),
        with(CONTROL, "l"),
        check("Ctrl+L shows the lyrics beside the list", |app| app.side() == Side::Lyrics),
        with(CONTROL, "j"),
        check("Ctrl+J shows what plays next", |app| app.side() == Side::Queue),
        check("the song that plays is remembered", |app| {
            let name = app.playing_song().and_then(|song| app.library.lasting_name(song));
            name.is_some() && app.settings.borrow().recent.first() == name.as_ref()
        }),
        key(Key::F11),
        check("F11 opens the full player", |app| app.ui().get_full()),
        key(Key::Escape),
        check("Esc leaves it", |app| !app.ui().get_full()),
        key(Key::F1),
        check("F1 shows the keys", |app| {
            page(app) == Page::Settings && slint::Model::row_count(&app.setting_model) > 20
        }),
    ]);
    all.extend(larger("walk"));
    all.into()
}

/// Everything becomes larger, and the window keeps its size.
fn larger(folder: impl Into<PathBuf>) -> Vec<Step> {
    const CONTROL: &[Key] = &[Key::Control];
    let folder: PathBuf = folder.into();
    let wide = |app: &App| {
        let window = app.window.window();
        (window.size().width, window.scale_factor())
    };
    let before = Rc::new(std::cell::Cell::new((0, 0.0)));
    let (first, second, third) = (before.clone(), before.clone(), before);
    let picture = |name: &str| folder.is_dir().then(|| Step::Picture(folder.join(name)));
    let mut steps = vec![
        check("a window with a size", move |app| {
            first.set(wide(app));
            wide(app).0 > 0
        }),
        with(CONTROL, "+"),
        with(CONTROL, "+"),
        check("Ctrl and + make everything larger", move |app| {
            let (old, new) = (second.get(), wide(app));
            println!("       {old:?} {new:?}");
            old.0 == new.0 && (new.1 / old.1 - 1.25).abs() < 0.01
        }),
    ];
    steps.extend(picture("12-larger.png"));
    steps.push(with(CONTROL, "0"));
    steps.push(check("Ctrl and 0 bring back the usual size", move |app| third.get() == wide(app)));
    steps.extend(picture("13-usual.png"));
    steps
}

/// Finds and plays real songs. The titles are chosen for their scripts and languages.
fn online_steps(folder: PathBuf) -> VecDeque<Step> {
    const CONTROL: &[Key] = &[Key::Control];
    const ALT: &[Key] = &[Key::Alt];
    let until = |what, test: fn(&App) -> bool| Step::Until(what, Box::new(test));
    let picture = |name: &str| Step::Picture(folder.join(name));
    let results = |app: &App| slint::Model::iter(&app.ui().get_found()).filter(|line| line.kind == 4).count() >= 3;
    fn suggestions(app: &App) -> usize {
        slint::Model::iter(&app.ui().get_found()).filter(|line| line.kind == 7).count()
    }
    let started = |app: &App| {
        let snapshot = app.snapshot.borrow();
        let new = snapshot.song.as_ref().is_some_and(|song| song.id.is_online());
        new && snapshot.state == PlayState::Playing && snapshot.position.now() < Duration::from_secs(20)
    };
    let mut all = vec![
        with(CONTROL, "5"),
        until("the front page has shelves", |app| page(app) == Page::Online && rows(app) >= 6),
        picture("1-home.png"),
        key(Key::DownArrow),
        key(Key::Return),
        until("a shelf opens", |app| matches!(page(app), Page::Playlist(_)) && rows(app) >= 1),
        picture("2-shelf.png"),
        with(ALT, Key::LeftArrow),
        check("Alt+Left returns to the front page", |app| page(app) == Page::Online),
    ];
    all.extend([
        with(CONTROL, "k"),
        until("the empty search recommends music", |app| {
            slint::Model::iter(&app.ui().get_found()).filter(|line| line.kind == 4 || line.kind == 5).count() >= 5
        }),
        picture("2a-ideas.png"),
    ]);
    all.extend("arij".chars().map(|c| with(&[], c.to_string())));
    all.extend([
        until("typing brings suggestions", |app| suggestions(app) >= 3),
        until("and results below them", results),
        check("with the artist who is meant", |app| {
            slint::Model::iter(&app.ui().get_found()).any(|line| {
                line.kind != 7 && line.note.contains("Arijit Singh") || line.kind == 5 && line.title == "Arijit Singh"
            })
        }),
        picture("2b-suggestions.png"),
        Step::Do(|app| app.found_pick(0, false)),
        until("a suggestion is searched for", |app| app.ui().get_query().len() > 4 && suggestions(app) == 0),
        until("its results are there", results),
        picture("2c-suggested.png"),
        key(Key::Escape),
    ]);
    for (name, text) in
        [("3-search.png", "tum hi ho arijit"), ("5-search.png", "群青 yoasobi"), ("7-search.png", "tamally maak")]
    {
        all.push(with(CONTROL, "k"));
        all.extend(text.chars().map(|c| with(&[], c.to_string())));
        all.extend([until("the search finds online songs", results), picture(name)]);
        // For this one the service names an album first, which Enter would open.
        all.push(if name == "7-search.png" {
            Step::Do(|app| {
                let song = slint::Model::iter(&app.ui().get_found()).position(|line| line.kind == 4);
                app.found_pick(song.map_or(-1, |at| at as i32), false);
            })
        } else {
            key(Key::Return)
        });
        all.extend([
            until("the chosen song plays", |app| {
                app.snapshot.borrow().position.now() < Duration::from_secs(20) && playing(app)
            }),
            until("a mix follows it", |app| app.queue.borrow().upcoming.len() >= 10),
            until("its cover arrives", |app| app.ui().get_small_cover().size().width > 0),
            until("sound runs", |app| app.snapshot.borrow().position.now() > Duration::from_secs(2)),
            Step::Do(|app| app.show_side(Side::Lyrics)),
            until("its lyrics arrive, with times", |app| app.ui().get_lyric_timing() >= 2),
            Step::Do(|app| app.send(Command::SeekTo(Duration::from_secs(70)))),
            until("and go along with the song", |app| app.ui().get_lyric_current() > 0),
            picture(match name {
                "3-search.png" => "4-lyrics.png",
                "5-search.png" => "6-lyrics.png",
                _ => "7a-lyrics.png",
            }),
        ]);
    }
    all.extend([
        Step::Do(|app| app.show_side(Side::Queue)),
        Step::Do(|app| app.send(Command::SeekTo(Duration::from_secs(100)))),
        until("a jump into the middle plays on", |app| {
            let now = app.snapshot.borrow().position;
            now.running && now.now() > Duration::from_secs(101)
        }),
        picture("8-queue.png"),
        Step::Do(|app| app.send(Command::Next)),
        until("the next song plays", started),
        with(CONTROL, "k"),
    ]);
    all.extend("top hits".chars().map(|c| with(&[], c.to_string())));
    all.extend([
        until("the search finds lists", |app| {
            slint::Model::iter(&app.ui().get_found()).filter(|line| line.kind == 5).count() >= 1
        }),
        picture("9-lists.png"),
        Step::Do(|app| {
            let line = slint::Model::iter(&app.ui().get_found()).position(|line| line.kind == 5);
            app.found_pick(line.map_or(-1, |at| at as i32), false);
        }),
        until("a list opens", |app| matches!(page(app), Page::Playlist(_)) && rows(app) >= 5),
        picture("10-list.png"),
        Step::Do(|app| app.row_play(3)),
        until("it plays from the chosen row", |app| playing(app) && !app.queue.borrow().upcoming.is_empty()),
        until("sound runs", |app| app.snapshot.borrow().position.now() > Duration::from_secs(2)),
        picture("11-playing.png"),
        check("nothing went wrong on the way", |app| app.snapshot.borrow().notice.is_none()),
    ]);
    all.extend(larger(&folder));
    // For the test from outside that follows.
    all.push(Step::Do(|app| app.change(|s| s.tray = true)));
    all.into()
}

/// Prints one line for each check, and at the end how many failed.
pub fn start(app: &Rc<App>, done: impl FnOnce() + 'static) {
    next(app, steps(), None, 0, done);
}

pub fn start_online(app: &Rc<App>, folder: PathBuf, done: impl FnOnce() + 'static) {
    next(app, online_steps(folder), None, 0, done);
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
        Some(Step::Until(what, test)) => {
            return wait_until(app, what, test, Instant::now(), (steps, place, failed), done);
        }
        Some(Step::Picture(path)) => {
            if let Err(error) = crate::driver::save_picture(app.window.window(), &path) {
                say(&format!("picture {}: {error}", path.display()), false);
            }
        }
        Some(Step::Do(act)) => act(app),
        Some(Step::Remember) => place = Some(here(app)),
        Some(Step::Same(what)) => say(what, place == Some(here(app))),
    }
    let app = app.clone();
    Timer::single_shot(Duration::from_millis(wait), move || next(&app, steps, place, failed, done));
}

type Rest = (VecDeque<Step>, Option<(Page, f32, Option<usize>)>, u32);

fn wait_until(
    app: &Rc<App>,
    what: &'static str,
    test: Box<dyn Fn(&App) -> bool>,
    begin: Instant,
    (steps, place, failed): Rest,
    done: impl FnOnce() + 'static,
) {
    let (good, time) = (test(app), begin.elapsed());
    if !good && time < Duration::from_secs(15) {
        let app = app.clone();
        let again = move || wait_until(&app, what, test, begin, (steps, place, failed), done);
        return Timer::single_shot(Duration::from_millis(20), again);
    }
    let snapshot = app.snapshot.borrow().clone();
    let refused = |notice: &melofy_api::Notice| matches!(notice.problem, Problem::Busy | Problem::Withheld);
    if !good && snapshot.notice.as_ref().is_some_and(refused) {
        // Not a fault of the program, and the rest cannot be tested now.
        println!("walk=refused by the service: {:?}", snapshot.notice);
        return done();
    }
    let song = snapshot.song.as_ref().map_or("", |song| &*song.title);
    println!("{} {what}: {} ms, {song:?}", if good { "ok    " } else { "FAILED" }, time.as_millis());
    if !good {
        println!("       saw: {snapshot:?} {:?}", app.queue.borrow().current);
    }
    next(app, steps, place, failed + u32::from(!good), done);
}
