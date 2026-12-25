//! The connection to the sound card.
//!
//! The device callback runs on a real-time thread, so it only touches a
//! lock-free ring buffer and a few atomics.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, ErrorKind, FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use rtrb::{Consumer, Producer, RingBuffer};
use serde::Serialize;

use super::equaliser::{Equaliser, Tone};
use super::Frame;

pub struct Shared {
    /// Frames taken from the ring buffer so far.
    pub consumed: AtomicU64,
    /// Everything written before this frame count is stale and is skipped.
    pub flush_to: AtomicU64,
    pub playing: AtomicBool,
    /// Set when the callback has faded to silence after pausing.
    pub silent: AtomicBool,
    /// Volume from 0 to 1, stored as the bits of an f32.
    pub volume: AtomicU32,
    /// The device disappeared or its configuration changed.
    pub broken: AtomicBool,
}

pub struct Output {
    pub stream: Stream,
    pub producer: Producer<Frame>,
    pub shared: Arc<Shared>,
    pub rate: u32,
    pub device_id: String,
    /// The requested device was not found, so the default one is used.
    pub fell_back: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

fn device_id(device: &Device) -> String {
    device.id().map(|id| id.to_string()).unwrap_or_default()
}

pub fn default_device_id() -> Option<String> {
    cpal::default_host().default_output_device().map(|d| device_id(&d))
}

pub fn devices() -> Vec<DeviceInfo> {
    let default = default_device_id();
    let Ok(devices) = cpal::default_host().output_devices() else { return vec![] };
    devices
        .map(|device| {
            let id = device_id(&device);
            let name = device
                .description()
                .map(|d| d.name().to_string())
                .unwrap_or_else(|_| "Unknown device".into());
            DeviceInfo { is_default: Some(&id) == default.as_ref(), id, name }
        })
        .collect()
}

impl Output {
    /// `preferred` is a device id; `None` follows the Windows default.
    pub fn open(preferred: Option<&str>, volume: f32, tone: Arc<Tone>) -> Result<Self, String> {
        let host = cpal::default_host();
        let chosen = preferred
            .and_then(|id| id.parse().ok())
            .and_then(|id| host.device_by_id(&id));
        let fell_back = preferred.is_some() && chosen.is_none();
        let device = chosen
            .or_else(|| host.default_output_device())
            .ok_or("No audio output device was found")?;
        let supported = device.default_output_config().map_err(|e| e.to_string())?;
        let format = supported.sample_format();
        let config: StreamConfig = supported.into();
        let rate = config.sample_rate;

        // One second of audio: enough to ride out slow disks, and seeking
        // skips it instantly.
        let (producer, consumer) = RingBuffer::new(rate as usize);
        let shared = Arc::new(Shared {
            consumed: AtomicU64::new(0),
            flush_to: AtomicU64::new(0),
            playing: AtomicBool::new(false),
            silent: AtomicBool::new(true),
            volume: AtomicU32::new(volume.to_bits()),
            broken: AtomicBool::new(false),
        });
        let callback = Callback::new(consumer, shared.clone(), config, tone);
        let stream = match format {
            SampleFormat::F32 => build::<f32>(&device, config, callback),
            SampleFormat::F64 => build::<f64>(&device, config, callback),
            SampleFormat::I16 => build::<i16>(&device, config, callback),
            SampleFormat::I24 => build::<cpal::I24>(&device, config, callback),
            SampleFormat::I32 => build::<i32>(&device, config, callback),
            SampleFormat::U8 => build::<u8>(&device, config, callback),
            other => return Err(format!("The output device uses an unsupported format ({other})")),
        }
        .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        log::info!("audio output: {} at {rate} Hz, {format}", device_id(&device));
        Ok(Self { stream, producer, shared, rate, device_id: device_id(&device), fell_back })
    }
}

fn build<T>(device: &Device, config: StreamConfig, mut callback: Callback) -> Result<Stream, cpal::Error>
where
    T: SizedSample + FromSample<f32>,
{
    let shared = callback.shared.clone();
    device.build_output_stream(
        config,
        move |data: &mut [T], _: &cpal::OutputCallbackInfo| callback.render(data),
        move |error: cpal::Error| match error.kind() {
            ErrorKind::Xrun | ErrorKind::RealtimeDenied | ErrorKind::DeviceChanged => {
                log::debug!("audio stream: {error}")
            }
            _ => {
                log::warn!("audio stream: {error}");
                shared.broken.store(true, Ordering::Release);
            }
        },
        None,
    )
}

struct Callback {
    consumer: Consumer<Frame>,
    shared: Arc<Shared>,
    channels: usize,
    tone: Arc<Tone>,
    equaliser: Equaliser,
    /// Smoothed volume, so changes and pausing never click.
    gain: f32,
    smoothing: f32,
    /// Last value sent out, and what is left of it after an abrupt jump.
    last: Frame,
    residue: Frame,
    decay: f32,
    starved: bool,
}

impl Callback {
    fn new(
        consumer: Consumer<Frame>,
        shared: Arc<Shared>,
        config: StreamConfig,
        tone: Arc<Tone>,
    ) -> Self {
        let rate = config.sample_rate as f32;
        Self {
            consumer,
            shared,
            channels: config.channels as usize,
            equaliser: Equaliser::new(rate, &tone),
            tone,
            gain: 0.0,
            smoothing: 1.0 - (-1.0 / (0.008 * rate)).exp(),
            last: [0.0; 2],
            residue: [0.0; 2],
            decay: (-1.0 / (0.003 * rate)).exp(),
            starved: true,
        }
    }

    fn render<T: SizedSample + FromSample<f32>>(&mut self, data: &mut [T]) {
        let mut consumed = self.shared.consumed.load(Ordering::Relaxed);
        let flush_to = self.shared.flush_to.load(Ordering::Acquire);
        if consumed < flush_to {
            let count = ((flush_to - consumed) as usize).min(self.consumer.slots());
            if let Ok(chunk) = self.consumer.read_chunk(count) {
                chunk.commit_all();
                consumed += count as u64;
            }
            self.residue = self.last;
        }

        let playing = self.shared.playing.load(Ordering::Acquire);
        let volume = f32::from_bits(self.shared.volume.load(Ordering::Relaxed));
        let target = if playing { volume } else { 0.0 };

        for output in data.chunks_mut(self.channels) {
            self.gain += (target - self.gain) * self.smoothing;
            let audible = playing || self.gain > 1e-4;
            let mut frame = [0.0; 2];
            if audible {
                match self.consumer.pop() {
                    Ok(next) => {
                        frame = self.equaliser.apply(next, &self.tone).map(|s| s * self.gain);
                        consumed += 1;
                        self.starved = false;
                    }
                    Err(_) if !self.starved => {
                        self.starved = true;
                        self.residue = self.last;
                    }
                    Err(_) => {}
                }
            } else {
                self.gain = 0.0;
            }
            for (sample, residue) in frame.iter_mut().zip(&mut self.residue) {
                *residue *= self.decay;
                *sample = (*sample + *residue).clamp(-1.0, 1.0);
            }
            self.last = frame;

            match output {
                [mono] => *mono = T::from_sample((frame[0] + frame[1]) * 0.5),
                [left, right, rest @ ..] => {
                    *left = T::from_sample(frame[0]);
                    *right = T::from_sample(frame[1]);
                    rest.fill(T::from_sample(0.0));
                }
                [] => {}
            }
        }
        self.shared.silent.store(!playing && self.gain == 0.0, Ordering::Release);
        self.shared.consumed.store(consumed, Ordering::Release);
    }
}
