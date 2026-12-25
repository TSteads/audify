//! Decodes audio files to stereo frames at the output sample rate.

use std::fs::File;
use std::path::Path;

use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{Time, TimeBase};

use super::resampler::Resampler;
use super::Frame;

/// Give up on a file after this many undecodable packets in a row.
const MAX_BAD_PACKETS: u32 = 200;

#[derive(Debug, thiserror::Error)]
pub enum DecodeError {
    #[error("the file could not be found")]
    Missing,
    #[error("the file could not be opened: {0}")]
    Io(std::io::Error),
    #[error("the format is not supported")]
    Unsupported,
    #[error("the file is damaged")]
    Damaged,
}

impl From<SymphoniaError> for DecodeError {
    fn from(error: SymphoniaError) -> Self {
        match error {
            SymphoniaError::IoError(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                DecodeError::Damaged
            }
            SymphoniaError::IoError(e) => DecodeError::Io(e),
            SymphoniaError::Unsupported(_) => DecodeError::Unsupported,
            _ => DecodeError::Damaged,
        }
    }
}

pub struct Info {
    pub duration: Option<f64>,
    pub sample_rate: u32,
    pub channels: usize,
}

struct Source {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    time_base: Option<TimeBase>,
    duration: Option<f64>,
    samples: Vec<f32>,
}

impl Source {
    fn open(path: &Path, gapless: bool) -> Result<Self, DecodeError> {
        let file = File::open(path).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => DecodeError::Missing,
            _ => DecodeError::Io(e),
        })?;
        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }
        let stream = MediaSourceStream::new(Box::new(file), Default::default());
        let format = symphonia::default::get_probe()
            .probe(&hint, stream, FormatOptions::default(), MetadataOptions::default())
            .map_err(|e| match e {
                SymphoniaError::IoError(io) if io.kind() != std::io::ErrorKind::UnexpectedEof => {
                    DecodeError::Io(io)
                }
                _ => DecodeError::Unsupported,
            })?;
        let track = format.default_track(TrackType::Audio).ok_or(DecodeError::Unsupported)?;
        let params = track
            .codec_params
            .as_ref()
            .and_then(|p| p.audio())
            .ok_or(DecodeError::Unsupported)?;
        let duration = match (track.time_base, track.duration) {
            (Some(base), Some(length)) => base.calc_duration(length).map(|t| t.as_secs_f64()),
            _ => None,
        }
        .or_else(|| Some(track.num_frames? as f64 / f64::from(params.sample_rate?)))
        .filter(|d| *d > 0.0);
        let options = AudioDecoderOptions::default().gapless(gapless);
        let decoder = symphonia::default::get_codecs().make_audio_decoder(params, &options)?;
        let (track_id, time_base) = (track.id, track.time_base);
        Ok(Self { format, decoder, track_id, time_base, duration, samples: Vec::new() })
    }

    /// Decodes the next packet as stereo at the file's own rate. Returns that
    /// rate, or `None` at the end.
    fn next(&mut self, frames: &mut Vec<Frame>) -> Result<Option<u32>, DecodeError> {
        let mut bad = 0;
        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(packet)) => packet,
                Ok(None) | Err(SymphoniaError::ResetRequired) => return Ok(None),
                // A truncated file simply ends early.
                Err(SymphoniaError::IoError(e))
                    if e.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    return Ok(None)
                }
                Err(SymphoniaError::DecodeError(_)) if bad < MAX_BAD_PACKETS => {
                    bad += 1;
                    continue;
                }
                Err(error) => return Err(error.into()),
            };
            if packet.track_id != self.track_id {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(buffer) => {
                    if buffer.frames() == 0 {
                        continue;
                    }
                    let rate = buffer.spec().rate();
                    let channels = buffer.num_planes();
                    self.samples.resize(buffer.samples_interleaved(), 0.0);
                    buffer.copy_to_slice_interleaved(&mut self.samples);
                    to_stereo(&self.samples, channels, frames);
                    return Ok(Some(rate));
                }
                Err(SymphoniaError::DecodeError(_)) if bad < MAX_BAD_PACKETS => bad += 1,
                Err(error) => return Err(error.into()),
            }
        }
    }
}

fn to_stereo(samples: &[f32], channels: usize, frames: &mut Vec<Frame>) {
    match channels {
        0 => {}
        1 => frames.extend(samples.iter().map(|s| [*s, *s])),
        2 => frames.extend(samples.as_chunks::<2>().0),
        // Surround: fold the centre and rear channels into the front pair.
        _ => frames.extend(samples.chunks_exact(channels).map(|c| {
            let at = |i: usize| c.get(i).copied().unwrap_or(0.0);
            let centre = at(2) * 0.707;
            let (rear_l, rear_r) = if channels >= 6 { (at(4), at(5)) } else { (at(3), at(4)) };
            [(at(0) + centre + rear_l * 0.707) * 0.5, (at(1) + centre + rear_r * 0.707) * 0.5]
        })),
    }
}

/// Opens a file far enough to know that it decodes.
pub fn inspect(path: &Path) -> Result<Info, DecodeError> {
    let mut source = Source::open(path, true)?;
    let mut frames = Vec::new();
    let sample_rate = source.next(&mut frames)?.ok_or(DecodeError::Damaged)?;
    let channels = source.decoder.codec_params().channels.as_ref().map_or(2, |c| c.count());
    Ok(Info { duration: source.duration, sample_rate, channels })
}

/// Decodes a whole file, handing over blocks of stereo frames.
pub fn decode_all(path: &Path, mut each: impl FnMut(&[Frame])) -> Result<(), DecodeError> {
    let mut source = Source::open(path, true)?;
    let mut frames = Vec::new();
    while source.next(&mut frames)?.is_some() {
        each(&frames);
        frames.clear();
    }
    Ok(())
}

/// A file being played, converted to the output rate.
pub struct TrackDecoder {
    source: Source,
    output_rate: u32,
    resampler: Option<(u32, Resampler)>,
    raw: Vec<Frame>,
    ready: Vec<Frame>,
    read: usize,
    /// Frames at the output rate still to be dropped after a seek.
    skip: u64,
    /// Position of the next frame handed out, in output frames.
    position: u64,
    finished: bool,
}

impl TrackDecoder {
    pub fn open(path: &Path, output_rate: u32, gapless: bool) -> Result<Self, DecodeError> {
        let mut decoder = Self {
            source: Source::open(path, gapless)?,
            output_rate,
            resampler: None,
            raw: Vec::new(),
            ready: Vec::new(),
            read: 0,
            skip: 0,
            position: 0,
            finished: false,
        };
        // Decode the first block now, so problems show up here.
        decoder.fill(1)?;
        Ok(decoder)
    }

    pub fn duration(&self) -> Option<f64> {
        self.source.duration
    }

    /// Whether the last frame has been handed out.
    pub fn finished(&self) -> bool {
        self.finished && self.read >= self.ready.len()
    }

    /// Treats the file as finished, whatever is left in it.
    pub fn abort(&mut self) {
        self.finished = true;
        self.read = self.ready.len();
    }

    /// Seconds of audio left, if the length is known.
    pub fn remaining(&self) -> Option<f64> {
        Some((self.duration()? - self.position as f64 / f64::from(self.output_rate)).max(0.0))
    }

    /// Jumps to a position and returns where playback actually continues.
    pub fn seek(&mut self, seconds: f64) -> Result<f64, DecodeError> {
        let limit = self.duration().map_or(f64::MAX, |d| (d - 0.05).max(0.0));
        let target = seconds.clamp(0.0, limit);
        let time = Time::try_from_secs_f64(target).ok_or(DecodeError::Damaged)?;
        let to = SeekTo::Time { time, track_id: Some(self.source.track_id) };
        let seeked = self.source.format.seek(SeekMode::Accurate, to)?;
        self.source.decoder.reset();
        // Seeking lands on a packet at or before the target; drop the rest.
        let early = self
            .source
            .time_base
            .and_then(|base| {
                let wanted = base.calc_time(seeked.required_ts)?.as_secs_f64();
                Some(wanted - base.calc_time(seeked.actual_ts)?.as_secs_f64())
            })
            .unwrap_or(0.0);
        self.skip = (early.max(0.0) * f64::from(self.output_rate)).round() as u64;
        self.position = (target * f64::from(self.output_rate)).round() as u64;
        self.ready.clear();
        self.read = 0;
        self.finished = false;
        if let Some((_, resampler)) = &mut self.resampler {
            resampler.reset();
        }
        Ok(target)
    }

    /// Makes sure at least `count` frames are ready, unless the file ends first.
    fn fill(&mut self, count: usize) -> Result<(), DecodeError> {
        if self.read > 0 {
            self.ready.drain(..self.read);
            self.read = 0;
        }
        while self.ready.len() < count && !self.finished {
            self.raw.clear();
            match self.source.next(&mut self.raw)? {
                Some(rate) if rate == self.output_rate => {
                    self.resampler = None;
                    self.ready.extend_from_slice(&self.raw);
                }
                Some(rate) => {
                    if self.resampler.as_ref().is_none_or(|(from, _)| *from != rate) {
                        self.resampler = Some((rate, Resampler::new(rate, self.output_rate)));
                    }
                    let (_, resampler) = self.resampler.as_mut().expect("set above");
                    resampler.process(&self.raw, &mut self.ready);
                }
                None => {
                    if let Some((_, resampler)) = &mut self.resampler {
                        resampler.flush(&mut self.ready);
                    }
                    self.finished = true;
                }
            }
            if self.skip > 0 {
                let dropped = self.skip.min(self.ready.len() as u64) as usize;
                self.ready.drain(..dropped);
                self.skip -= dropped as u64;
            }
        }
        Ok(())
    }

    /// Fills `output` and returns how many frames were written. Fewer than
    /// asked for means the file has ended.
    pub fn read(&mut self, output: &mut [Frame]) -> Result<usize, DecodeError> {
        if self.ready.len() - self.read < output.len() {
            self.fill(output.len())?;
        }
        let count = output.len().min(self.ready.len() - self.read);
        output[..count].copy_from_slice(&self.ready[self.read..self.read + count]);
        self.read += count;
        self.position += count as u64;
        Ok(count)
    }
}
