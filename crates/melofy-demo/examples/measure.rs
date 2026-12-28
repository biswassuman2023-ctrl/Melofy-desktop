//! Prints memory and times of the generated library.
//!
//! `cargo run --release -p melofy-demo --example measure`

use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

use melofy_api::{AlbumId, Library, SongId, Sort};
use melofy_demo::{ALBUMS, DemoLibrary, SONGS};

struct Counting;
static USED: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

// SAFETY: every call goes unchanged to the system allocator; only sizes are counted.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let used = USED.fetch_add(layout.size(), Relaxed) + layout.size();
        PEAK.fetch_max(used, Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        USED.fetch_sub(layout.size(), Relaxed);
        unsafe { System.dealloc(pointer, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// Fastest, middle and slowest time in milliseconds.
fn time<T>(name: &str, runs: usize, mut work: impl FnMut(usize) -> T) {
    let mut times: Vec<f64> = (0..runs)
        .map(|run| {
            let start = Instant::now();
            black_box(work(run));
            start.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    times.sort_by(f64::total_cmp);
    println!(
        "{name:<34} min {:7.2}  median {:7.2}  max {:7.2} ms  ({runs} runs)",
        times[0],
        times[runs / 2],
        times[runs - 1]
    );
}

fn main() {
    let megabytes = |bytes: usize| bytes as f64 / 1_048_576.0;
    time("create", 15, |_| DemoLibrary::new(None));
    PEAK.store(USED.load(Relaxed), Relaxed);
    let before = USED.load(Relaxed);
    let library = DemoLibrary::new(None);
    println!(
        "memory after creating              {:.2} MB, peak {:.2} MB",
        megabytes(USED.load(Relaxed) - before),
        megabytes(PEAK.load(Relaxed) - before)
    );
    for sort in [Sort::RecentlyAdded, Sort::Title, Sort::Artist, Sort::Year] {
        time(&format!("first songs list, {sort:?}"), 1, |_| library.songs("", sort));
        time(&format!("first albums list, {sort:?}"), 1, |_| library.albums("", sort));
    }
    library.artists("");
    println!("memory with all sort orders        {:.2} MB", megabytes(USED.load(Relaxed) - before));
    time("songs list again", 100, |_| library.songs("", Sort::Title));
    for filter in ["e", "the", "radio", "zzzz", "the kettle on", "रात", "の", "a e i o u n t s"] {
        println!("  \"{filter}\" finds {} songs", library.songs(filter, Sort::Title).len());
        time(&format!("songs \"{filter}\""), 50, |_| library.songs(filter, Sort::Title));
    }
    time("albums \"the\"", 50, |_| library.albums("the", Sort::Title));
    time("40 rows of songs", 50, |run| {
        (0..40).map(|i| library.song(SongId((run * 997 + i * 13) as u32 % SONGS as u32))).collect::<Vec<_>>()
    });
    time("cover 1000 px, 300 albums", 300, |run| library.cover(AlbumId(run as u32), 1000));
    time("cover 432 px", 300, |run| library.cover(AlbumId(run as u32), 432));
    time("cover 88 px", 300, |run| library.cover(AlbumId((run * 7 % ALBUMS) as u32), 88));
}
