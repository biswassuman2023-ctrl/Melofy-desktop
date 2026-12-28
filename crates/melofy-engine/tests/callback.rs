//! The callback rule: no allocation and no lock on the audio thread.

mod support;
use support::*;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering::*};
use std::time::Duration;

use melofy_engine::*;

struct Watching;
static IN_CALLBACK: AtomicU64 = AtomicU64::new(0);
thread_local!(static INSIDE: Cell<bool> = const { Cell::new(false) });

fn note() {
    if INSIDE.try_with(Cell::get).unwrap_or(false) {
        IN_CALLBACK.fetch_add(1, Relaxed);
    }
}

// SAFETY: forwards everything unchanged to the system allocator and only counts.
unsafe impl GlobalAlloc for Watching {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note();
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        note();
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Watching = Watching;

/// Every kind of command runs while the callback is watched. The callback runs on its own thread
/// as fast as it can, so that it meets every state of the engine.
#[test]
fn the_callback_never_allocates_and_never_waits() {
    let b = Bench::new(48_000);
    let song = wav(48_000, &noise(1, 200_000));
    b.start(track(1, &song));
    b.wait_for(|e| matches!(e, Event::Started { .. }));
    let mut renderer = b.probe.take_renderer().expect("an open output");
    let stop = std::sync::atomic::AtomicBool::new(false);
    let counted = std::sync::atomic::AtomicU64::new(0);
    let (calls, worst) = std::thread::scope(|s| {
        let callback = s.spawn(|| {
            let mut out = vec![0.0f32; 480 * 2];
            let (mut calls, mut worst) = (0u64, Duration::ZERO);
            while !stop.load(Acquire) {
                let begin = std::time::Instant::now();
                INSIDE.set(true);
                renderer.render(&mut out, 2);
                INSIDE.set(false);
                worst = worst.max(begin.elapsed());
                calls += 1;
                counted.store(calls, Release);
                std::thread::sleep(ms(1));
            }
            (calls, worst)
        });
        // At least 300 commands, and enough callbacks even when the computer is busy.
        let begin = std::time::Instant::now();
        let mut i = 0u64;
        while i < 300 || (counted.load(Acquire) < 500 && begin.elapsed() < ms(30_000)) {
            i += 1;
            match i % 7 {
                0 => b.engine.load(track(1000 + i, &song), Duration::ZERO),
                1 | 4 => b.engine.set_next(Some(track(2000 + i, &song))),
                2 => b.engine.seek(ms(i * 10)),
                3 => b.engine.pause(),
                5 => b.engine.play(),
                _ => b.engine.set_volume(i as f32 / 300.0),
            }
            std::thread::sleep(ms(5));
        }
        stop.store(true, Release);
        callback.join().unwrap()
    });
    println!("{calls} callbacks, slowest {worst:?}, allocations inside: {}", IN_CALLBACK.load(Relaxed));
    assert!(calls > 300);
    assert_eq!(IN_CALLBACK.load(Relaxed), 0);
}

/// If the callback needed any lock of the engine, it would wait here for ever: the control thread
/// is stopped in the middle of its work.
#[test]
fn the_callback_runs_while_the_control_thread_is_stopped() {
    let (output, probe) = MemoryOutput::new(48_000);
    let (tx, rx) = std::sync::mpsc::channel();
    let (hold, held) = std::sync::mpsc::channel::<()>();
    let engine = Engine::new(Box::new(output), Config::default(), move |e| {
        if matches!(e, Event::Moved { .. }) {
            let _ = tx.send(());
            let _ = held.recv_timeout(Duration::from_secs(5));
        }
    })
    .unwrap();
    engine.play();
    engine.load(track(1, &wav(48_000, &noise(1, 200_000))), Duration::ZERO);
    probe.pull(1_000);
    engine.seek(ms(2_000));
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    let begin = std::time::Instant::now();
    for _ in 0..1_000 {
        probe.pull_now(480);
    }
    let took = begin.elapsed();
    println!("1,000 callbacks while the control thread stands still: {took:?}");
    assert!(took < Duration::from_secs(2));
    let _ = hold.send(());
}
