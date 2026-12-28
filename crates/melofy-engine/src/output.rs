//! Where the sound goes: a real device, or memory for tests.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use crate::render::{Renderer, STEREO};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputError {
    NoDevice,
    Refused,
}

pub trait OutputStream {
    fn play(&self);
    fn pause(&self);
}

/// Builds the renderer for the device's sample rate.
pub type MakeRenderer<'a> = &'a mut dyn FnMut(u32) -> Renderer;
/// Called from any thread when the stream has ended by itself.
pub type OnLost = Box<dyn Fn() + Send + Sync>;

/// Opened and used on the control thread only.
pub trait OutputBackend: Send {
    /// Takes effect with the next [`open`](Self::open).
    fn choose(&mut self, _device: Option<String>) {}
    fn open(&mut self, make: MakeRenderer<'_>, lost: OnLost) -> Result<Box<dyn OutputStream>, OutputError>;
}

// ---- Device ----------------------------------------------------------------------------------

/// The Windows default device in shared mode, through cpal. cpal follows a change of the default
/// device by itself.
#[derive(Default)]
pub struct CpalOutput {
    /// Runs around each callback; used by the device test to watch the audio thread.
    pub watch: Option<fn(entering: bool)>,
    /// The device that the user chose; otherwise the one of Windows.
    pub device: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// Stays the same after a restart.
    pub id: String,
    pub name: String,
}

/// Speakers, headphones and the like that can be chosen. Takes some milliseconds.
pub fn devices() -> Vec<Device> {
    let Ok(found) = cpal::default_host().output_devices() else { return Vec::new() };
    let known = |device: cpal::Device| {
        let name = device.description().ok()?.name().to_owned();
        Some(Device { id: device.id().ok()?.to_string(), name })
    };
    found.filter_map(known).collect()
}

fn wanted(id: &str) -> Option<cpal::Device> {
    cpal::default_host().device_by_id(&id.parse().ok()?)
}

/// Largest piece rendered at once, so that conversion needs only a fixed buffer.
const PIECE_FRAMES: usize = 512;

struct CpalStream(cpal::Stream);

impl OutputStream for CpalStream {
    fn play(&self) {
        let _ = self.0.play();
    }
    fn pause(&self) {
        let _ = self.0.pause();
    }
}

impl OutputBackend for CpalOutput {
    fn choose(&mut self, device: Option<String>) {
        self.device = device;
    }

    fn open(&mut self, make: MakeRenderer<'_>, lost: OnLost) -> Result<Box<dyn OutputStream>, OutputError> {
        let chosen = self.device.as_deref().and_then(wanted);
        let device = chosen.or_else(|| cpal::default_host().default_output_device()).ok_or(OutputError::NoDevice)?;
        let supported = device.default_output_config().map_err(|_| OutputError::NoDevice)?;
        let config: cpal::StreamConfig = supported.config();
        let renderer = make(config.sample_rate);
        let stream = match supported.sample_format() {
            cpal::SampleFormat::F32 => build::<f32>(&device, config, renderer, lost, self.watch),
            cpal::SampleFormat::I16 => build::<i16>(&device, config, renderer, lost, self.watch),
            cpal::SampleFormat::I32 => build::<i32>(&device, config, renderer, lost, self.watch),
            _ => return Err(OutputError::Refused),
        }?;
        stream.play().map_err(|_| OutputError::Refused)?;
        Ok(Box::new(CpalStream(stream)))
    }
}

fn build<T: cpal::SizedSample + cpal::FromSample<f32>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mut renderer: Renderer,
    lost: OnLost,
    watch: Option<fn(bool)>,
) -> Result<cpal::Stream, OutputError> {
    let channels = usize::from(config.channels);
    let rate = config.sample_rate;
    let mut piece = vec![0.0f32; PIECE_FRAMES * channels];
    device
        .build_output_stream(
            config,
            move |data: &mut [T], info: &cpal::OutputCallbackInfo| {
                if let Some(watch) = watch {
                    watch(true);
                }
                let time = info.timestamp();
                let ahead = time.playback.duration_since(time.callback);
                renderer.set_latency((ahead.as_secs_f32() * rate as f32) as u32);
                for out in data.chunks_mut(piece.len()) {
                    let part = &mut piece[..out.len()];
                    renderer.render(part, channels);
                    for (o, s) in out.iter_mut().zip(part) {
                        *o = T::from_sample(*s);
                    }
                }
                if let Some(watch) = watch {
                    watch(false);
                }
            },
            move |error| {
                use cpal::ErrorKind as K;
                // These two and drop-outs leave the stream running.
                if !matches!(error.kind(), K::DeviceChanged | K::RealtimeDenied | K::Xrun) {
                    lost();
                }
            },
            None,
        )
        .map_err(|_| OutputError::Refused)
}

// ---- Memory ----------------------------------------------------------------------------------

struct Slot {
    renderer: Option<Renderer>,
    lost: Option<OnLost>,
    rate: u32,
    plugged: bool,
    opened: u32,
}

/// An output without a device. The test takes the audio out with a [`MemoryProbe`], at any speed.
pub struct MemoryOutput(Arc<Mutex<Slot>>);

#[derive(Clone)]
pub struct MemoryProbe(Arc<Mutex<Slot>>);

struct MemoryStream(Arc<Mutex<Slot>>);

fn lock(slot: &Mutex<Slot>) -> std::sync::MutexGuard<'_, Slot> {
    slot.lock().unwrap_or_else(PoisonError::into_inner)
}

impl MemoryOutput {
    pub fn new(rate: u32) -> (Self, MemoryProbe) {
        let slot = Slot { renderer: None, lost: None, rate, plugged: true, opened: 0 };
        let slot = Arc::new(Mutex::new(slot));
        (Self(slot.clone()), MemoryProbe(slot))
    }
}

impl OutputBackend for MemoryOutput {
    fn open(&mut self, make: MakeRenderer<'_>, lost: OnLost) -> Result<Box<dyn OutputStream>, OutputError> {
        let mut slot = lock(&self.0);
        if !slot.plugged {
            return Err(OutputError::NoDevice);
        }
        slot.renderer = Some(make(slot.rate));
        slot.lost = Some(lost);
        slot.opened += 1;
        Ok(Box::new(MemoryStream(self.0.clone())))
    }
}

impl OutputStream for MemoryStream {
    fn play(&self) {}
    fn pause(&self) {}
}

impl Drop for MemoryStream {
    fn drop(&mut self) {
        lock(&self.0).renderer = None;
    }
}

impl MemoryProbe {
    /// The next `frames` stereo frames. Waits for the engine instead of recording holes, because a
    /// computer that decodes slowly must not change the result of a test.
    ///
    /// # Panics
    /// After ten seconds without progress: the engine hangs.
    pub fn pull(&self, frames: usize) -> Vec<f32> {
        self.try_pull(frames, Duration::from_secs(10)).unwrap_or_else(|| {
            let state = lock(&self.0).renderer.as_ref().map(Renderer::describe);
            panic!("the engine hangs: {state:?}")
        })
    }

    pub fn try_pull(&self, frames: usize, patience: Duration) -> Option<Vec<f32>> {
        let mut out = vec![0.0; frames * STEREO];
        let mut done = 0;
        let mut progress = Instant::now();
        while done < frames {
            let n = lock(&self.0).renderer.as_mut().and_then(|renderer| {
                let n = renderer.ready_frames((frames - done).min(1024));
                if let Some(n) = n {
                    renderer.render(&mut out[done * STEREO..(done + n) * STEREO], STEREO);
                }
                if let Some(control) = renderer.shared().control.get() {
                    control.unpark();
                }
                n
            });
            if let Some(n) = n {
                done += n;
                progress = Instant::now();
            } else if progress.elapsed() > patience {
                return None;
            } else {
                std::thread::sleep(Duration::from_micros(50));
            }
        }
        Some(out)
    }

    /// Renders like a device would: no waiting, holes become silence.
    pub fn pull_now(&self, frames: usize) -> Vec<f32> {
        let mut out = vec![0.0; frames * STEREO];
        if let Some(renderer) = lock(&self.0).renderer.as_mut() {
            renderer.render(&mut out, STEREO);
        }
        out
    }

    /// Simulates pulling the plug. The next stream will have `rate`.
    pub fn unplug(&self, rate: u32) {
        let lost = {
            let mut slot = lock(&self.0);
            slot.plugged = false;
            slot.rate = rate;
            slot.renderer = None;
            slot.lost.take()
        };
        if let Some(lost) = lost {
            lost();
        }
    }

    pub fn plug_in(&self) {
        lock(&self.0).plugged = true;
    }

    /// What the renderer waits for, for the message of a failed test.
    pub fn describe(&self) -> Option<String> {
        lock(&self.0).renderer.as_ref().map(Renderer::describe)
    }

    /// How often a stream was opened.
    pub fn opened(&self) -> u32 {
        lock(&self.0).opened
    }

    /// Takes the renderer out, for tests that call it directly.
    pub fn take_renderer(&self) -> Option<Renderer> {
        lock(&self.0).renderer.take()
    }
}
