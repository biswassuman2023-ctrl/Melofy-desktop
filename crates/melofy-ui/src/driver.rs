//! Test driver: puts the window into a known state, takes pictures and counts frames.
//! Without test options it only applies the start size.

use std::cell::RefCell;
use std::io::Write;
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use melofy_api::{AlbumId, Between, Command, LibraryStatus, MusicFolder, ScanProgress, Side, Sleep, SongId, Timing};
use slint::{ComponentHandle, Timer, TimerMode};

use crate::app::App;
use crate::collection::Page;
use crate::options::{Options, Scene};

pub fn start_size(options: &Options) -> (f32, f32) {
    options.size.unwrap_or(match options.scene {
        Some(Scene::Strip) => (720.0, 800.0),
        Some(Scene::Large) => (1920.0, 1080.0),
        _ => (1280.0, 800.0),
    })
}

/// Where test windows open: `MELOFY_TEST_PLACE=RIGHT,TOP` names their upper right corner in physical
/// pixels, so that a wide one never reaches into the screen beside it.
pub fn start_place(options: &Options) -> Option<(i32, i32)> {
    let place = std::env::var("MELOFY_TEST_PLACE").ok()?;
    let (right, top) = place.split_once(',')?;
    let (right, top): (i32, i32) = (right.trim().parse().ok()?, top.trim().parse().ok()?);
    let width = start_size(options).0 * options.test.scale_factor.unwrap_or(1.0);
    // The invisible border of Windows counts as well.
    Some((right - width.ceil() as i32 - 16, top))
}

pub fn start(app: &Rc<App>) {
    let options = app.options.clone();
    let test = options.test.clone();
    if let Some(factor) = test.scale_factor {
        let (width, height) = start_size(&options);
        let size = ((width * factor).round() as u32, (height * factor).round() as u32);
        let window = app.window.window();
        window.dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged { scale_factor: factor });
        // The toolkit remembers the size it was given and applies it once more, with a caption that
        // is not there; so it learns the new one, and the frame corrects it afterwards.
        window.set_size(slint::PhysicalSize::new(size.0, size.1));
        later(app, 60, move |app| app.resize(size.0, size.1));
    }
    if let Some(scene) = options.scene {
        // After the first layout, so that rows and places are known.
        later(app, 120, move |app| show(app, scene));
    }
    if let Some(path) = test.snapshot {
        later(app, 120 + test.settle.as_millis() as u64, move |app| {
            match snapshot(app, &path) {
                Ok(()) => println!("snapshot={}", path.display()),
                Err(error) => eprintln!("snapshot failed: {error}"),
            }
            quit();
        });
        return;
    }
    if let Some(folder) = test.walk_online {
        return later(app, 1000, |app| crate::walk::start_online(app, folder, quit));
    }
    if test.walk {
        return later(app, 1000, |app| crate::walk::start(app, quit));
    }
    if let Some(times) = test.cycles {
        later(app, 1500, move |app| cycle(app, times));
        return;
    }
    let frames = test.frames.map(|path| (path, Rc::new(RefCell::new(Log::default()))));
    if let Some((_, log)) = &frames {
        let log = log.clone();
        watch_display(app, &log);
        let watched = Rc::downgrade(app);
        let registered = app.window.window().set_rendering_notifier(move |state, _| {
            let log = &mut *log.borrow_mut();
            match state {
                slint::RenderingState::BeforeRendering => log.begun = Some(Instant::now()),
                slint::RenderingState::AfterRendering => {
                    if log.frames.is_empty() {
                        // Until the picture is ready; the display shows it with its next refresh.
                        log.first = melofy_platform::system::since_process_start();
                    }
                    let now = Instant::now();
                    let doing = watched.upgrade().and_then(|app| Some(app.lyrics.try_borrow().ok()?.doing()));
                    let drawing = log.begun.map_or(Duration::ZERO, |begun| now - begun);
                    log.frames.push(Frame { at: now, drawing, doing: doing.unwrap_or("rest") });
                }
                _ => {}
            }
        });
        if registered.is_err() {
            eprintln!("this renderer cannot report frames");
        }
    }
    let warm_up = Duration::from_millis(2500);
    if test.scroll {
        later(app, 2400, scroll);
    }
    if let Some(seconds) = test.seconds {
        later(app, (warm_up.as_secs_f32() * 1000.0 + seconds * 1000.0) as u64, move |_| {
            if let Some((path, log)) = &frames {
                report(path, &log.borrow(), seconds);
            }
            quit();
        });
    }
}

fn quit() {
    // Fails only if the loop has ended, which is what is wanted.
    let _ = slint::quit_event_loop();
}

fn later(app: &Rc<App>, wait: u64, run: impl FnOnce(&Rc<App>) + 'static) {
    let app = Rc::downgrade(app);
    Timer::single_shot(Duration::from_millis(wait), move || {
        if let Some(app) = app.upgrade() {
            run(&app);
        }
    });
}

fn show(app: &Rc<App>, scene: Scene) {
    let ui = app.ui();
    match scene {
        Scene::Albums => {}
        Scene::AlbumOpen | Scene::Strip | Scene::Large => app.open_album(1),
        Scene::Songs => {
            app.go(Page::Songs);
            app.row_click(4, false, false);
        }
        Scene::Artists => app.go(Page::Artists),
        Scene::Artist => {
            // Somebody with enough albums to show the order of years.
            let found = app
                .library
                .artists("")
                .iter()
                .copied()
                .find(|id| app.library.artist(*id).is_some_and(|a| a.albums >= 5));
            if let Some(artist) = found {
                app.go(Page::Artist(artist));
            }
        }
        Scene::Playlists => app.go(Page::Playlists),
        Scene::Playlist => {
            let found = app
                .library
                .playlists("")
                .iter()
                .copied()
                .find(|id| app.library.playlist(*id).is_some_and(|p| p.songs > 5));
            if let Some(playlist) = found {
                app.go(Page::Playlist(playlist));
            }
        }
        Scene::Queue => {
            for album in [2, 3, 4] {
                app.send(first_song(app, AlbumId(album)).map_or(Command::Play, Command::AddToQueue));
            }
            app.show_side(Side::Queue);
        }
        Scene::Menu => {
            app.set_cursor(Some(3), None, true);
            app.row_menu(3, app.window.get_list_x() + 160.0, app.window.get_list_y() + 150.0);
        }
        Scene::Home => {
            let first = |album: u32| first_song(app, AlbumId(album)).and_then(|song| app.library.lasting_name(song));
            let recent = [1, 5, 8, 11, 3, 6].into_iter().filter_map(first).collect();
            app.keep_recent(recent);
            app.go(Page::Online);
            app.recent_changed();
        }
        Scene::Drawer => ui.invoke_toggle_drawer(),
        Scene::Chosen => {
            app.change(|s| s.song_columns.year = true);
            app.go(Page::Songs);
            app.row_click(2, false, false);
            app.row_click(5, false, true);
            app.row_click(8, true, false);
        }
        Scene::Sort => {
            app.go(Page::Songs);
            ui.invoke_sort_menu(app.window.get_list_x() + 300.0, 98.0);
        }
        Scene::Settings => {
            pretend(app, None, true);
            app.open_setting("Appearance");
        }
        Scene::Account => app.open_setting("Account"),
        Scene::Together => app.open_setting("Together"),
        Scene::Connections => {
            app.change(|s| s.discord = true);
            app.open_setting("Connections");
        }
        Scene::Theme => {
            app.open_setting("Appearance");
            app.ui().invoke_setting_choose("theme".into(), 7);
        }
        Scene::MiniStrip => {
            app.change(|s| s.mini_strip = true);
            app.set_compact(true);
        }
        Scene::About => app.open_setting("About"),
        Scene::Playback => {
            app.change(|s| s.between = Between::Blend);
            app.open_setting("Playback");
        }
        Scene::Sound => app.open_setting("Sound"),
        Scene::Words => app.open_setting("Lyrics"),
        Scene::Equaliser => {
            app.open_setting("Equaliser");
            ui.invoke_shape_picked(5);
        }
        Scene::Outside => app.open_setting("Windows"),
        Scene::Keyboard => app.open_setting("Keyboard"),
        Scene::Timer => {
            app.send(Command::Sleep(Some(Sleep::After(Duration::from_secs(29 * 60 + 30)))));
            app.change(|s| s.speed = 1.25);
            later(app, 200, |app| {
                let window = app.window.window();
                let size = window.size().to_logical(window.scale_factor());
                app.ui().invoke_timer_menu(size.width - 220.0, app.window.get_bar_y() + 18.0);
            });
        }
        Scene::Search => app.open_search(Some("low")),
        Scene::Ideas => app.open_search(None),
        Scene::Filtered => app.go_filtered(Page::Songs, "low"),
        Scene::Undo => app.say_undo("Lantern Street left the queue.", crate::app::Undo::Queue),
        Scene::Scanning => {
            pretend(app, Some(ScanProgress { done: 420, total: 1000 }), true);
            app.describe();
        }
        Scene::Away => {
            pretend(app, None, false);
            app.show_empty();
        }
        Scene::Names => {
            let songs = |text: &str| {
                app.library.albums(text, Default::default()).first().and_then(|album| first_song(app, *album))
            };
            if let Some(song) = songs("बारिश") {
                play(app, song);
            }
            for text in ["নদীর", "மழையின்", "صوت", "海"] {
                app.send(songs(text).map_or(Command::Play, Command::AddToQueue));
            }
            app.go_filtered(Page::Albums, "बारिश");
            later(app, 500, |app| {
                app.open_album(0);
                app.show_side(Side::Queue);
            });
        }
        Scene::Lyrics => lyrics(app, |timing, text| timing == Timing::Word && scripts(text) == 0 && longest(text) < 60),
        Scene::LyricsSide => {
            lyrics(app, |timing, text| timing == Timing::Word && scripts(text) == 0 && longest(text) < 60);
            app.set_full(false);
            app.show_side(Side::Lyrics);
        }
        Scene::LyricsLine => lyrics(app, |timing, _| timing == Timing::Line),
        Scene::LyricsLong => lyrics(app, |timing, text| timing != Timing::None && longest(text) > 90),
        Scene::LyricsScripts => lyrics(app, |timing, text| timing != Timing::None && scripts(text) >= 2),
        Scene::LyricsNone => {
            let all = app.library.songs("", Default::default());
            if let Some(song) = all.iter().copied().find(|song| app.library.lyrics(*song).is_none()) {
                play(app, song);
            }
            app.set_full(true);
        }
        Scene::Compact => app.set_compact(true),
        Scene::Empty => app.show_empty(),
    }
}

/// Shows music folders although the generated library has none.
fn pretend(app: &App, scan: Option<ScanProgress>, available: bool) {
    let folder = |path: &str, available| MusicFolder { path: path.into(), available };
    let folders = vec![folder(r"D:\Music", available), folder(r"E:\Recordings\Concerts", false)];
    app.shown_status.replace(Some(LibraryStatus { folders, scan, ..LibraryStatus::default() }));
}

fn first_song(app: &App, album: AlbumId) -> Option<SongId> {
    app.library.album_songs(album).first().copied()
}

fn longest(text: &str) -> usize {
    text.lines().map(|line| line.chars().count()).max().unwrap_or(0)
}

/// Number of non-Latin blocks of letters in a text, counted by the upper bits of the code.
fn scripts(text: &str) -> usize {
    let mut blocks: Vec<u32> =
        text.chars().filter(|c| c.is_alphabetic() && *c as u32 > 0x300).map(|c| c as u32 >> 8).collect();
    blocks.sort_unstable();
    blocks.dedup();
    blocks.len()
}

fn play(app: &App, song: SongId) {
    if let Some(details) = app.library.song(song) {
        app.send(Command::PlayAlbum { album: details.album, from: Some(song) });
    }
}

/// Plays the first song whose lyrics match, from the middle of its third line.
fn lyrics(app: &Rc<App>, fits: impl Fn(Timing, &str) -> bool) {
    let all = app.library.songs("", Default::default());
    let found = all.iter().take(2_000).find_map(|song| {
        let lyrics = app.library.lyrics(*song)?;
        let text: Vec<&str> = lyrics.lines.iter().map(|line| line.text.as_str()).collect();
        fits(lyrics.timing, &text.join("\n")).then_some((*song, lyrics))
    });
    let Some((song, lyrics)) = found else {
        eprintln!("no song of the library has such lyrics");
        return;
    };
    play(app, song);
    let widest = (1..lyrics.lines.len()).max_by_key(|index| lyrics.lines[*index].text.chars().count()).unwrap_or(0);
    let line = if longest(&lyrics.lines[widest].text) > 90 { widest } else { 2.min(lyrics.lines.len() - 1) };
    let line = &lyrics.lines[line];
    app.send(Command::SeekTo(line.start + line.end.saturating_sub(line.start).mul_f32(0.4)));
    app.set_full(true);
}

fn snapshot(app: &App, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let compact = app.compact.borrow();
    let window = compact.as_ref().map_or(app.window.window(), |compact| compact.window());
    save_picture(window, path)
}

pub fn save_picture(window: &slint::Window, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let picture = window.take_snapshot()?;
    let mut encoder = png::Encoder::new(std::fs::File::create(path)?, picture.width(), picture.height());
    encoder.set_color(png::ColorType::Rgba);
    encoder.write_header()?.write_image_data(picture.as_bytes())?;
    Ok(())
}

// ---- Frames ------------------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Frame {
    /// End of the drawing.
    at: Instant,
    drawing: Duration,
    doing: &'static str,
}

/// Writes down each refresh of the display, on a thread of its own, until the program ends.
fn watch_display(app: &Rc<App>, log: &Rc<RefCell<Log>>) {
    let refreshes = log.borrow().refreshes.clone();
    app.when_ready(move |app| {
        let Some(display) =
            crate::window::handle(app.window.window()).and_then(melofy_platform::display::Display::of_window)
        else {
            return eprintln!("the refresh of the display is not known");
        };
        std::thread::spawn(move || {
            while display.wait() {
                refreshes.lock().unwrap().push(Instant::now());
            }
        });
    });
}

/// The number of the refresh that was the last one before a moment. Counted by time, so that a
/// refresh this program slept through does not shift the numbers.
fn refresh_numbers(refreshes: &[Instant]) -> (f64, Vec<(Instant, i64)>) {
    let mut steps: Vec<f64> = refreshes.windows(2).map(|pair| (pair[1] - pair[0]).as_secs_f64()).collect();
    steps.sort_by(f64::total_cmp);
    let period = steps.get(steps.len() / 2).copied().unwrap_or(0.0);
    let mut number = 0;
    let numbers = refreshes
        .iter()
        .enumerate()
        .map(|(index, at)| {
            if index > 0 {
                number += ((*at - refreshes[index - 1]).as_secs_f64() / period).round() as i64;
            }
            (*at, number)
        })
        .collect();
    (period * 1000.0, numbers)
}

#[derive(Default)]
struct Log {
    refreshes: Arc<Mutex<Vec<Instant>>>,
    first: Option<Duration>,
    begun: Option<Instant>,
    frames: Vec<Frame>,
}

fn report(path: &Path, log: &Log, seconds: f32) {
    println!("first_frame_ms={:.0}", log.first.unwrap_or_default().as_secs_f32() * 1000.0);
    let Some(end) = log.frames.last().map(|frame| frame.at) else {
        return println!("frames=0 seconds={seconds}");
    };
    // The start of the window is not part of the measurement.
    let from = Instant::now() - Duration::from_secs_f32(seconds);
    let kept: Vec<_> = log.frames.iter().copied().filter(|frame| frame.at >= from).collect();
    let mut gaps: Vec<f32> = kept.windows(2).map(|pair| (pair[1].at - pair[0].at).as_secs_f32() * 1000.0).collect();
    let mut work: Vec<f32> = kept.iter().map(|frame| frame.drawing.as_secs_f32() * 1000.0).collect();
    let (period, refreshes) = refresh_numbers(&log.refreshes.lock().unwrap());
    let written = std::fs::File::create(path).and_then(|mut file| {
        writeln!(file, "frame,ms,draw_ms,refresh,into_refresh_ms,doing")?;
        for (index, frame) in kept.iter().enumerate() {
            let last = refreshes[..refreshes.partition_point(|(at, _)| *at <= frame.at)].last();
            let (number, into) =
                last.map_or((-1, 0.0), |(at, number)| (*number, (frame.at - *at).as_secs_f64() * 1000.0));
            let at = (frame.at - from).as_secs_f64() * 1000.0;
            writeln!(
                file,
                "{index},{at:.3},{:.3},{number},{into:.3},{}",
                frame.drawing.as_secs_f64() * 1000.0,
                frame.doing
            )?;
        }
        Ok(())
    });
    if let Err(error) = written {
        eprintln!("the frame log could not be written: {error}");
    }
    gaps.sort_by(f32::total_cmp);
    work.sort_by(f32::total_cmp);
    let pick = |list: &[f32], part: f32| {
        list.get(((list.len() as f32 * part) as usize).min(list.len().saturating_sub(1))).copied().unwrap_or(0.0)
    };
    let at = |part: f32| pick(&gaps, part);
    let late = gaps.iter().filter(|gap| **gap > 16.7).count();
    println!(
        "frames={} seconds={seconds} median_ms={:.2} p95_ms={:.2} p99_ms={:.2} max_ms={:.2} over_16.7={late} draw_median_ms={:.2} draw_p99_ms={:.2} last_frame_s_ago={:.1} refresh_ms={period:.4}",
        kept.len(),
        at(0.5),
        at(0.95),
        at(0.99),
        at(1.0),
        pick(&work, 0.5),
        pick(&work, 0.99),
        end.elapsed().as_secs_f32(),
    );
}

/// From the first to the last song and back, about 9,000 rows per second.
fn scroll(app: &Rc<App>) {
    app.go(Page::Songs);
    let start = Instant::now();
    let weak = Rc::downgrade(app);
    let timer = Rc::new(Timer::default());
    let own = timer.clone();
    // Faster than any display, so that each frame finds a new position.
    timer.start(TimerMode::Repeated, Duration::from_millis(4), move || {
        let Some(app) = weak.upgrade() else { return own.stop() };
        let state = app.collection.borrow();
        let last = state.geometry.max_scroll(700.0);
        drop(state);
        let way = (start.elapsed().as_secs_f32() * 324_000.0) % (2.0 * last);
        app.scroll_to(if way > last { 2.0 * last - way } else { way }, false);
    });
}

// ---- Memory ------------------------------------------------------------------------------------

/// Shows and leaves every screen `times` times. Each step gets a few frames.
fn cycle(app: &Rc<App>, times: u32) {
    type Step = fn(&Rc<App>);
    const STEPS: [Step; 12] = [
        |app| app.open_album(1),
        |app| app.close_album(false),
        |app| app.go(Page::Songs),
        |app| app.go(Page::Artists),
        |app| app.row_click(0, false, false),
        |app| app.go(Page::Playlists),
        |app| app.toggle_side(Side::Lyrics),
        |app| app.toggle_side(Side::Queue),
        |app| app.set_full(true),
        |app| app.set_full(false),
        |app| app.set_compact(true),
        |app| app.set_compact(false),
    ];
    let before = Rc::new(std::cell::Cell::new(0.0));
    let done = Rc::new(std::cell::Cell::new(0_usize));
    let weak = Rc::downgrade(app);
    let timer = Rc::new(Timer::default());
    let own = timer.clone();
    timer.start(TimerMode::Repeated, Duration::from_millis(60), move || {
        let Some(app) = weak.upgrade() else { return own.stop() };
        let step = done.replace(done.get() + 1);
        // The first five rounds fill caches of fonts and shapes; growth counts from there.
        if step == STEPS.len() * 5 {
            before.set(private_mb());
            println!("private_mb_before={:.1}", before.get());
        }
        if step >= STEPS.len() * (5 + times as usize) {
            app.go(Page::Albums);
            own.stop();
            let before = before.get();
            return later(&app, 1500, move |_| {
                println!("private_mb_after={:.1} growth={:.1} rounds={times}", private_mb(), private_mb() - before);
                quit();
            });
        }
        STEPS[step % STEPS.len()](&app);
    });
}

/// Committed private memory of this process, the value of the performance targets.
fn private_mb() -> f64 {
    #[cfg(windows)]
    {
        #[repr(C)]
        #[derive(Default)]
        struct Counters {
            size: u32,
            faults: u32,
            sizes: [usize; 9],
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentProcess() -> isize;
            fn K32GetProcessMemoryInfo(process: isize, counters: *mut Counters, size: u32) -> i32;
        }
        let mut counters = Counters { size: size_of::<Counters>() as u32, ..Counters::default() };
        // SAFETY: the structure has the layout of PROCESS_MEMORY_COUNTERS_EX and its true size.
        let known = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.size) };
        // Private bytes are the last field.
        if known != 0 { counters.sizes[8] as f64 / 1_048_576.0 } else { 0.0 }
    }
    #[cfg(not(windows))]
    0.0
}
