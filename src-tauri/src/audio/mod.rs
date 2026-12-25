//! The audio engine. It knows nothing about the library, the queue or the
//! interface: it plays files, reports what is audible, and keeps going no
//! matter what the windows are doing.

pub mod decoder;
pub mod engine;
pub mod equaliser;
mod output;
mod resampler;
pub mod waveform;

/// One stereo sample.
pub type Frame = [f32; 2];
