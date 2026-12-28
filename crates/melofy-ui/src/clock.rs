//! The rhythm of everything that moves without a click: words, and the fields behind them.
//!
//! A timer knows nothing of the display. Its pictures end at any point of a refresh and are then
//! shown 2, 3 or 4 refreshes apart. This clock waits for the display itself and counts.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::*};
use std::time::{Duration, Instant};

/// Refreshes from one picture to the next: the slowest even rhythm that keeps 60 per second.
/// 3 at 180 Hz (60), 2 at 144 Hz (72), 1 at 60 and 75 Hz.
pub fn divisor(rate: f32) -> u32 {
    // One per cent for displays of 59.94 Hz and the like, whose multiples are a little short, too.
    ((rate * 1.01 / 60.0) as u32).max(1)
}

#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    /// Only the background moves, so most pictures are left out.
    resting: AtomicBool,
    /// The last picture was not begun yet; another one would only queue up.
    waiting: AtomicBool,
}

/// Runs until it is dropped.
pub struct Clock {
    shared: Arc<Shared>,
    pub monitor: isize,
}

impl Clock {
    /// Calls `picture` on the thread of the clock, every time with true if the background may
    /// move, which happens about `background` times per second.
    #[cfg(windows)]
    pub fn start(window: isize, rate: f32, background: u32, picture: impl Fn(bool) + Send + 'static) -> Option<Self> {
        let display = melofy_platform::display::Display::of_window(window)?;
        let shared = Arc::new(Shared::default());
        let clock = Self { shared: shared.clone(), monitor: display.monitor() };
        let divisor = divisor(rate);
        let slow = (rate / divisor as f32 / background.max(1) as f32).round().max(1.0) as u32;
        let refresh = Duration::from_secs_f32(1.0 / rate);
        let run = move || {
            melofy_platform::display::be_punctual();
            let mut count = 0_u32;
            while !shared.stop.load(Relaxed) {
                // Sleeping into the middle of the last refresh saves waking up for the others.
                if divisor > 1 {
                    std::thread::sleep(refresh.mul_f32(divisor as f32 - 1.0 + 0.4));
                }
                if !display.wait() {
                    // The display is off. Nobody sees anything, but the words must go on.
                    std::thread::sleep(Duration::from_millis(100));
                }
                count = count.wrapping_add(1);
                let background = count.is_multiple_of(slow);
                if !background && shared.resting.load(Relaxed) || shared.waiting.swap(true, AcqRel) {
                    continue;
                }
                picture(background);
            }
        };
        std::thread::Builder::new().name("melofy-clock".into()).spawn(run).ok()?;
        Some(clock)
    }

    #[cfg(not(windows))]
    pub fn start(_: isize, _: f32, _: u32, _: impl Fn(bool) + Send + 'static) -> Option<Self> {
        None
    }

    /// The interface has begun the picture.
    pub fn begun(&self) {
        self.shared.waiting.store(false, Release);
    }

    pub fn rest(&self, resting: bool) {
        self.shared.resting.store(resting, Relaxed);
    }
}

impl Drop for Clock {
    fn drop(&mut self) {
        // Not joined: the thread sees this within one picture and holds nothing of the window.
        self.shared.stop.store(true, Relaxed);
    }
}

/// Asks at most once per second.
#[derive(Default)]
pub struct Seldom(Option<Instant>);

impl Seldom {
    pub fn now(&mut self) -> bool {
        let due = self.0.is_none_or(|last| last.elapsed() >= Duration::from_secs(1));
        if due {
            self.0 = Some(Instant::now());
        }
        due
    }
}

#[cfg(test)]
mod tests {
    use super::divisor;

    #[test]
    fn rhythm_is_even_and_never_below_sixty() {
        for (rate, expected) in [
            (180.0, 3),
            (144.0, 2),
            (143.86, 2),
            (120.0, 2),
            (119.88, 2),
            (165.0, 2),
            (240.0, 4),
            (75.0, 1),
            (60.0, 1),
            (59.94, 1),
            (50.0, 1),
            (24.0, 1),
        ] {
            assert_eq!(divisor(rate), expected, "{rate} Hz");
        }
    }
}
