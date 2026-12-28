//! The engine as its users see it.

use std::io;
use std::path::PathBuf;
use std::sync::atomic::Ordering::*;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{JoinHandle, Thread};
use std::time::Duration;

use crate::control::{Command, Control, Timeline};
use crate::output::{OutputBackend, OutputError};
use crate::render::Shared;
use crate::source::{Cancel, FileSource, Reason, Source};

pub type OpenSource = dyn Fn(&Cancel) -> io::Result<Box<dyn Source>> + Send + Sync;

/// A song to play. `open` runs on the song's own thread, may be slow, and may be called again.
#[derive(Clone)]
pub struct Track {
    /// Chosen by the caller and repeated in every event. Must be different for every load.
    pub ticket: u64,
    pub open: Arc<OpenSource>,
}

impl Track {
    pub fn new(ticket: u64, open: impl Fn(&Cancel) -> io::Result<Box<dyn Source>> + Send + Sync + 'static) -> Self {
        Self { ticket, open: Arc::new(open) }
    }

    pub fn file(ticket: u64, path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        Self::new(ticket, move |_| Ok(Box::new(FileSource::open(&path)?)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum State {
    #[default]
    Idle,
    /// Playing was asked for, but there is not enough audio yet.
    Buffering,
    Playing,
    Paused,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Warning {
    /// The file ended earlier than it says.
    CutOff,
    /// Parts were unusable and became silence.
    Damaged,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// This song is audible from now on, or stands at its start when paused.
    Started {
        ticket: u64,
        length: Option<Duration>,
        codec: &'static str,
        rate: u32,
    },
    /// The next song is decoded far enough to follow without a gap.
    Prepared {
        ticket: u64,
    },
    /// The position jumped within the current song.
    Moved {
        ticket: u64,
    },
    State(State),
    Warning {
        ticket: u64,
        warning: Warning,
    },
    /// The song cannot be played (further). The prepared next song follows by itself.
    Failed {
        ticket: u64,
        reason: Reason,
    },
    /// Nothing is left to play.
    Ended,
    OutputLost(OutputError),
    OutputBack {
        rate: u32,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct Config {
    /// How long a source may stay away before its song is given up.
    pub patience: Duration,
    /// Length of the buffer between decoding and the device.
    pub ring: Duration,
    /// Audio needed before a song starts. Two or three periods of a Windows device (10 ms).
    pub start: Duration,
    /// Audio needed to go on after the buffer ran empty. Longer, to avoid stuttering.
    pub rebuffer: Duration,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            patience: Duration::from_secs(15),
            ring: Duration::from_millis(250),
            start: Duration::from_millis(30),
            rebuffer: Duration::from_millis(200),
        }
    }
}

/// What is audible now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clock {
    pub ticket: Option<u64>,
    pub position: Duration,
    pub running: bool,
}

pub struct Engine {
    commands: Sender<Command>,
    control: Thread,
    join: Option<JoinHandle<()>>,
    shared: Arc<Shared>,
    timeline: Arc<Mutex<Timeline>>,
}

impl Engine {
    /// `on_event` is called on the control thread and must return quickly.
    pub fn new(
        output: Box<dyn OutputBackend>,
        config: Config,
        on_event: impl Fn(Event) + Send + 'static,
    ) -> io::Result<Self> {
        let shared = Arc::new(Shared::default());
        let timeline = Arc::new(Mutex::new(Timeline::default()));
        let (commands, inbox) = channel();
        let (shared2, timeline2, sender) = (shared.clone(), timeline.clone(), commands.clone());
        let join = std::thread::Builder::new().name("melofy-control".into()).spawn(move || {
            Control::new(output, config, shared2, timeline2, sender, Box::new(on_event)).run(&inbox);
        })?;
        let control = join.thread().clone();
        let _ = shared.control.set(control.clone());
        Ok(Self { commands, control, join: Some(join), shared, timeline })
    }

    fn send(&self, command: Command) {
        let _ = self.commands.send(command);
        self.control.unpark();
    }

    /// Replaces everything and starts at `from`. If the ticket is the prepared next song, that one
    /// is used and starts at once.
    pub fn load(&self, track: Track, from: Duration) {
        self.send(Command::Load(track, from));
    }

    /// Prepares the song that follows without a gap. Can be changed at any time, even when its
    /// first samples are already waiting in the buffer.
    pub fn set_next(&self, track: Option<Track>) {
        self.send(Command::SetNext(track));
    }

    pub fn play(&self) {
        self.send(Command::Play);
    }

    pub fn pause(&self) {
        // Directly as well, so that the sound fades at the next callback.
        self.shared.playing.store(false, Release);
        self.send(Command::Pause);
    }

    pub fn seek(&self, to: Duration) {
        self.send(Command::Seek(to));
    }

    pub fn stop(&self) {
        self.send(Command::Stop);
    }

    /// 0.0 to 1.0, as a factor for the samples.
    pub fn set_volume(&self, volume: f32) {
        self.shared.set_volume(volume);
    }

    pub fn clock(&self) -> Clock {
        let timeline = self.timeline.lock().unwrap_or_else(PoisonError::into_inner);
        let audible = self.shared.audible(timeline.rate);
        let (ticket, position) = timeline.at(audible);
        Clock { ticket, position, running: ticket.is_some() && self.shared.is_running() }
    }

    /// How often the buffer ran empty during playback.
    pub fn starvations(&self) -> u32 {
        self.shared.starved.load(Relaxed)
    }

    /// Returns when all earlier commands have been carried out. For tests.
    pub fn sync(&self) {
        let (tx, rx) = channel();
        self.send(Command::Sync(tx));
        let _ = rx.recv_timeout(Duration::from_secs(10));
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.send(Command::Quit);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}
