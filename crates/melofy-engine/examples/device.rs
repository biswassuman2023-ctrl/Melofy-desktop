//! Measures the engine on the real output device, silently (volume 0).
//!
//!     device FOLDER_WITH_SONGS [SECONDS] [MILLISECONDS_BETWEEN_ACTIONS]
//!
//! Counts callbacks, their duration, allocations inside them and drop-outs, while songs change and
//! seeks happen. Prints the time from a command until its audio leaves the callback, and every ten
//! seconds the least memory that was held in that time: a leak would make it rise steadily.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering::*};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use melofy_engine::*;

static ALLOCATIONS: AtomicU64 = AtomicU64::new(0);
static HELD: AtomicI64 = AtomicI64::new(0);
static BLOCKS: AtomicI64 = AtomicI64::new(0);
static CALLS: AtomicU64 = AtomicU64::new(0);
static LONGEST: AtomicU64 = AtomicU64::new(0);
static TOTAL: AtomicU64 = AtomicU64::new(0);
thread_local! {
    static INSIDE: Cell<Option<Instant>> = const { Cell::new(None) };
}

struct Counting;
fn note() {
    if INSIDE.try_with(|i| i.get().is_some()).unwrap_or(false) {
        ALLOCATIONS.fetch_add(1, Relaxed);
    }
}
// SAFETY: forwards everything unchanged to the system allocator and only counts.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note();
        HELD.fetch_add(layout.size() as i64, Relaxed);
        BLOCKS.fetch_add(1, Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        note();
        HELD.fetch_sub(layout.size() as i64, Relaxed);
        BLOCKS.fetch_sub(1, Relaxed);
        unsafe { System.dealloc(ptr, layout) }
    }
}
#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn watch(entering: bool) {
    if entering {
        INSIDE.set(Some(Instant::now()));
    } else if let Some(begin) = INSIDE.take() {
        let ns = begin.elapsed().as_nanos() as u64;
        CALLS.fetch_add(1, Relaxed);
        TOTAL.fetch_add(ns, Relaxed);
        LONGEST.fetch_max(ns, Relaxed);
    }
}

fn main() {
    let mut args = std::env::args_os().skip(1);
    let folder = PathBuf::from(args.next().expect("a folder with songs"));
    let seconds: u64 = args.next().and_then(|s| s.to_str()?.parse().ok()).unwrap_or(30);
    let pause: u64 = args.next().and_then(|s| s.to_str()?.parse().ok()).unwrap_or(700);
    let mut files: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|f| f.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| ["wav", "flac", "mp3", "ogg", "opus", "m4a"].iter().any(|x| e == *x)))
        .collect();
    files.sort();
    let (tx, rx) = channel();
    let begin = Instant::now();
    let output = Box::new(CpalOutput { watch: Some(watch), device: None });
    let engine = Engine::new(output, Config::default(), move |e| {
        let _ = tx.send((Instant::now(), e));
    })
    .unwrap();
    engine.set_volume(0.0);
    engine.play();
    let mut asked = begin;
    let (mut ticket, mut starts, mut seeks) = (1u64, Vec::new(), Vec::new());
    let file = |n: u64| Track::file(n, &files[(n as usize * 7) % files.len()]);
    engine.load(file(ticket), Duration::ZERO);
    let mut act = Instant::now() + Duration::from_millis(900);
    let mut turn = 0;
    let (mut least, mut window) = ((i64::MAX, i64::MAX), begin);
    starts.reserve(100_000);
    seeks.reserve(100_000);
    while begin.elapsed() < Duration::from_secs(seconds) {
        for (at, event) in rx.try_iter() {
            match event {
                Event::Started { ticket: t, .. } => {
                    if t == ticket && turn % 2 == 0 {
                        starts.push(at.duration_since(asked));
                    }
                    ticket = ticket.max(t) + 1;
                    engine.set_next(Some(file(ticket)));
                }
                Event::Ended | Event::Failed { .. } | Event::OutputLost(_) => println!("{event:?}"),
                _ => {}
            }
        }
        least = (least.0.min(HELD.load(Relaxed)), least.1.min(BLOCKS.load(Relaxed)));
        if window.elapsed() > Duration::from_secs(10) {
            println!("{:.0} s: at least {} KB in {} blocks", begin.elapsed().as_secs_f32(), least.0 / 1024, least.1);
            (least, window) = ((i64::MAX, i64::MAX), Instant::now());
        }
        if Instant::now() > act {
            act += Duration::from_millis(pause);
            turn += 1;
            asked = Instant::now();
            if turn % 2 == 0 {
                ticket += 1;
                engine.load(file(ticket), Duration::ZERO);
            } else {
                // The song has just started, so only the seek can bring the clock past the target.
                let target = Duration::from_millis(5_000);
                engine.seek(target);
                while engine.clock().position <= target && asked.elapsed() < Duration::from_secs(2) {
                    std::thread::sleep(Duration::from_micros(500));
                }
                seeks.push(asked.elapsed());
            }
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let show = |name: &str, list: &mut Vec<Duration>| {
        list.sort();
        if let (Some(a), Some(b)) = (list.first(), list.last()) {
            println!("{name}: n {}, median {:?}, range {a:?} to {b:?}", list.len(), list[list.len() / 2]);
        }
    };
    show("load until sound", &mut starts);
    show("seek until sound", &mut seeks);
    let calls = CALLS.load(Relaxed);
    println!(
        "{calls} callbacks, mean {:.1} us, longest {:.1} us, allocations inside {}, buffer ran empty {} times",
        TOTAL.load(Relaxed) as f64 / calls.max(1) as f64 / 1000.0,
        LONGEST.load(Relaxed) as f64 / 1000.0,
        ALLOCATIONS.load(Relaxed),
        engine.starvations()
    );
}
