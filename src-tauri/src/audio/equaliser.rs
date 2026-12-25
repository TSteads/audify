//! Ten bands that can be made louder or quieter.
//!
//! This works on the sound right before it goes out, so that moving a slider
//! is heard at once. What the user chose is in `Tone`; the real-time thread
//! follows it in small steps, which avoids clicks.

use std::sync::atomic::{AtomicU32, Ordering};

use super::Frame;

pub const BANDS: usize = 10;
/// The middle of each band in Hz, one octave apart.
pub const FREQUENCIES: [f32; BANDS] =
    [31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
/// The most a band can be changed, in decibels.
pub const RANGE: f32 = 12.0;
/// How wide a band is. With this, neighbours just meet.
const Q: f32 = 1.41;
/// How far the sound moves towards what is wanted in one step, in decibels.
const STEP: f32 = 0.5;
/// Frames between two steps.
const STEP_FRAMES: usize = 64;

/// The chosen settings, shared with the real-time thread.
#[derive(Default)]
pub struct Tone {
    gains: [AtomicU32; BANDS],
    /// Lowers everything, so that raised bands do not distort.
    headroom: AtomicU32,
}

impl Tone {
    pub fn set(&self, gains: [f32; BANDS]) {
        for (stored, gain) in self.gains.iter().zip(gains) {
            stored.store(gain.to_bits(), Ordering::Relaxed);
        }
        self.headroom.store((-loudest(&gains)).to_bits(), Ordering::Relaxed);
    }

    fn load(&self) -> ([f32; BANDS], f32) {
        let gains = std::array::from_fn(|i| f32::from_bits(self.gains[i].load(Ordering::Relaxed)));
        (gains, f32::from_bits(self.headroom.load(Ordering::Relaxed)))
    }
}

/// How much louder the loudest tone gets, in decibels.
fn loudest(gains: &[f32; BANDS]) -> f32 {
    const RATE: f32 = 48_000.0;
    let filters: [Shape; BANDS] = std::array::from_fn(|i| Shape::peak(FREQUENCIES[i], gains[i], RATE));
    (0..=120)
        .map(|i| 20.0 * 1000f32.powf(i as f32 / 120.0))
        .map(|tone| filters.iter().map(|f| f.response(tone, RATE)).sum::<f32>())
        .fold(0.0, f32::max)
}

/// The numbers of one filter, after Robert Bristow-Johnson's cookbook.
#[derive(Clone, Copy)]
struct Shape {
    b: [f32; 3],
    a: [f32; 2],
}

impl Shape {
    fn peak(frequency: f32, gain: f32, rate: f32) -> Self {
        // Above what the device can play, there is nothing to change.
        if gain == 0.0 || frequency >= rate * 0.45 {
            return Self { b: [1.0, 0.0, 0.0], a: [0.0, 0.0] };
        }
        let level = 10f32.powf(gain / 40.0);
        let angle = std::f32::consts::TAU * frequency / rate;
        let (sin, cos) = angle.sin_cos();
        let alpha = sin / (2.0 * Q);
        let whole = 1.0 + alpha / level;
        Self {
            b: [(1.0 + alpha * level) / whole, -2.0 * cos / whole, (1.0 - alpha * level) / whole],
            a: [-2.0 * cos / whole, (1.0 - alpha / level) / whole],
        }
    }

    /// How much louder a tone gets, in decibels.
    fn response(&self, frequency: f32, rate: f32) -> f32 {
        let angle = std::f64::consts::TAU * f64::from(frequency / rate);
        let size = |c: [f32; 3]| {
            let [x, y, z] = c.map(f64::from);
            let real = x + y * angle.cos() + z * (2.0 * angle).cos();
            let imaginary = y * angle.sin() + z * (2.0 * angle).sin();
            real * real + imaginary * imaginary
        };
        (10.0 * (size(self.b) / size([1.0, self.a[0], self.a[1]])).log10()) as f32
    }
}

pub struct Equaliser {
    rate: f32,
    gains: [f32; BANDS],
    headroom: f32,
    /// `headroom` as a factor.
    level: f32,
    shapes: [Shape; BANDS],
    memory: [[Frame; 2]; BANDS],
    until_step: usize,
}

impl Equaliser {
    pub fn new(rate: f32, tone: &Tone) -> Self {
        let (gains, headroom) = tone.load();
        let mut equaliser = Self {
            rate,
            gains,
            headroom,
            level: 1.0,
            shapes: [Shape::peak(0.0, 0.0, rate); BANDS],
            memory: [[[0.0; 2]; 2]; BANDS],
            until_step: 0,
        };
        equaliser.shape();
        equaliser
    }

    fn shape(&mut self) {
        self.shapes = std::array::from_fn(|i| Shape::peak(FREQUENCIES[i], self.gains[i], self.rate));
        self.level = 10f32.powf(self.headroom / 20.0);
    }

    fn step(&mut self, tone: &Tone) {
        let (gains, headroom) = tone.load();
        if gains == self.gains && headroom == self.headroom {
            return;
        }
        let towards = |now: f32, wanted: f32| now + (wanted - now).clamp(-STEP, STEP);
        self.gains = std::array::from_fn(|i| towards(self.gains[i], gains[i]));
        self.headroom = towards(self.headroom, headroom);
        self.shape();
    }

    pub fn apply(&mut self, mut frame: Frame, tone: &Tone) -> Frame {
        if self.until_step == 0 {
            self.until_step = STEP_FRAMES;
            self.step(tone);
        }
        self.until_step -= 1;
        for ((shape, memory), gain) in self.shapes.iter().zip(&mut self.memory).zip(&self.gains) {
            if *gain == 0.0 {
                *memory = [[0.0; 2]; 2];
                continue;
            }
            for (side, sample) in frame.iter_mut().enumerate() {
                let x = *sample;
                let y = shape.b[0] * x + memory[0][side];
                memory[0][side] = shape.b[1] * x - shape.a[0] * y + memory[1][side];
                memory[1][side] = shape.b[2] * x - shape.a[1] * y;
                *sample = y;
            }
        }
        frame.map(|s| s * self.level)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How much louder a tone comes out, in decibels.
    fn measure(tone: &Tone, frequency: f32) -> f32 {
        let rate = 48_000.0;
        let mut equaliser = Equaliser::new(rate, tone);
        let (mut before, mut after) = (0.0f64, 0.0f64);
        for i in 0..48_000 {
            let x = (std::f64::consts::TAU * f64::from(frequency) * f64::from(i) / 48_000.0).sin() as f32 * 0.5;
            let [left, right] = equaliser.apply([x, x], tone);
            assert_eq!(left, right);
            assert!(left.abs() <= 0.52, "too loud: {left}");
            if i > 24_000 {
                before += f64::from(x * x);
                after += f64::from(left * left);
            }
        }
        (10.0 * (after / before).log10()) as f32
    }

    #[test]
    fn changes_the_chosen_band_and_leaves_room() {
        let tone = Tone::default();
        assert!(measure(&tone, 1000.0).abs() < 0.001);
        let mut gains = [0.0; BANDS];
        gains[5] = 9.0;
        tone.set(gains);
        // The raised band stays as it is, and everything else gets quieter.
        assert!(measure(&tone, 1000.0).abs() < 0.2);
        assert!((measure(&tone, 60.0) + 9.0).abs() < 0.3);
        gains[5] = -12.0;
        tone.set(gains);
        assert!((measure(&tone, 1000.0) + 12.0).abs() < 0.2);
        assert!(measure(&tone, 60.0).abs() < 0.2);
    }

    #[test]
    fn never_exceeds_full_volume() {
        let tone = Tone::default();
        tone.set([RANGE; BANDS]);
        for frequency in [31.0, 90.0, 700.0, 3000.0, 15_000.0] {
            assert!(measure(&tone, frequency) < 0.1);
        }
    }

    #[test]
    fn follows_changes_without_jumps() {
        let tone = Tone::default();
        let mut equaliser = Equaliser::new(48_000.0, &tone);
        let mut last = equaliser.apply([0.5; 2], &tone)[0];
        tone.set([-RANGE; BANDS]);
        for _ in 0..48_000 {
            let now = equaliser.apply([0.5; 2], &tone)[0];
            assert!((now - last).abs() < 0.03);
            last = now;
        }
        assert_eq!(equaliser.gains, [-RANGE; BANDS]);
    }
}
