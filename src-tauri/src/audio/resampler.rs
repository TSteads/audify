//! Sample-rate conversion with a windowed-sinc filter.

use super::Frame;

const HALF_TAPS: usize = 24;
const PHASES: usize = 256;

pub struct Resampler {
    /// Input frames consumed per output frame.
    step: f64,
    /// Position of the next output frame within `buffer`.
    position: f64,
    half: usize,
    /// Filter coefficients: `PHASES + 1` rows of `2 * half` taps.
    table: Vec<f32>,
    buffer: Vec<Frame>,
}

impl Resampler {
    pub fn new(from: u32, to: u32) -> Self {
        let step = f64::from(from) / f64::from(to);
        // When reducing the rate, lower the cutoff to avoid aliasing, and widen
        // the filter to match.
        let cutoff = (1.0 / step).min(1.0) * 0.97;
        let half = (HALF_TAPS as f64 * step.max(1.0)).ceil() as usize;
        let mut table = Vec::with_capacity((PHASES + 1) * half * 2);
        for phase in 0..=PHASES {
            let fraction = phase as f64 / PHASES as f64;
            let row: Vec<f64> = (0..half * 2)
                .map(|tap| {
                    let x = tap as f64 - (half as f64 - 1.0) - fraction;
                    sinc(x * cutoff) * cutoff * kaiser(x / half as f64)
                })
                .collect();
            // Normalise each phase so constant input stays constant.
            let sum: f64 = row.iter().sum();
            table.extend(row.iter().map(|c| (c / sum) as f32));
        }
        Self {
            step,
            position: (half - 1) as f64,
            half,
            table,
            buffer: vec![[0.0; 2]; half - 1],
        }
    }

    pub fn process(&mut self, input: &[Frame], output: &mut Vec<Frame>) {
        self.buffer.extend_from_slice(input);
        let taps = self.half * 2;
        loop {
            let base = self.position as usize;
            if base + self.half >= self.buffer.len() {
                break;
            }
            let phase = (self.position - base as f64) * PHASES as f64;
            let row = phase as usize;
            let blend = (phase - row as f64) as f32;
            let a = &self.table[row * taps..(row + 1) * taps];
            let b = &self.table[(row + 1) * taps..(row + 2) * taps];
            let start = base + 1 - self.half;
            let mut frame = [0.0f32; 2];
            for ((sample, a), b) in self.buffer[start..start + taps].iter().zip(a).zip(b) {
                let c = a + (b - a) * blend;
                frame[0] += sample[0] * c;
                frame[1] += sample[1] * c;
            }
            output.push(frame);
            self.position += self.step;
        }
        let used = (self.position as usize + 1).saturating_sub(self.half).min(self.buffer.len());
        self.buffer.drain(..used);
        self.position -= used as f64;
    }

    /// Emits what is still inside the filter at the end of a song.
    pub fn flush(&mut self, output: &mut Vec<Frame>) {
        let tail = vec![[0.0; 2]; self.half];
        self.process(&tail, output);
    }

    pub fn reset(&mut self) {
        self.buffer.clear();
        self.buffer.resize(self.half - 1, [0.0; 2]);
        self.position = (self.half - 1) as f64;
    }
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-9 {
        1.0
    } else {
        let x = x * std::f64::consts::PI;
        x.sin() / x
    }
}

fn kaiser(x: f64) -> f64 {
    const BETA: f64 = 9.0;
    if x.abs() >= 1.0 {
        return 0.0;
    }
    bessel(BETA * (1.0 - x * x).sqrt()) / bessel(BETA)
}

fn bessel(x: f64) -> f64 {
    let (mut sum, mut term) = (1.0, 1.0);
    for k in 1..40 {
        term *= (x / (2.0 * k as f64)).powi(2);
        sum += term;
        if term < sum * 1e-12 {
            break;
        }
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    fn convert(from: u32, to: u32, hz: f64, block: usize) -> Vec<Frame> {
        let input: Vec<Frame> = (0..from)
            .map(|i| [(f64::from(i) * hz * TAU / f64::from(from)).sin() as f32; 2])
            .collect();
        let mut resampler = Resampler::new(from, to);
        let mut output = Vec::new();
        for chunk in input.chunks(block) {
            resampler.process(chunk, &mut output);
        }
        resampler.flush(&mut output);
        output
    }

    #[test]
    fn keeps_length_and_waveform() {
        for (from, to) in [(44_100, 48_000), (48_000, 44_100), (96_000, 48_000), (22_050, 48_000)] {
            let output = convert(from, to, 1000.0, 1152);
            assert!((output.len() as i64 - i64::from(to)).abs() <= 1, "{from}->{to}: {}", output.len());
            for (i, frame) in output.iter().enumerate().skip(2000).take(to as usize - 4000) {
                let expected = (i as f64 * 1000.0 * TAU / f64::from(to)).sin();
                assert!((f64::from(frame[0]) - expected).abs() < 1e-3, "{from}->{to} at {i}");
            }
        }
    }

    #[test]
    fn removes_frequencies_that_would_alias() {
        // 30 kHz cannot exist at 44.1 kHz and must not fold back as a tone.
        let output = convert(96_000, 44_100, 30_000.0, 4096);
        let peak = output[2000..40_000].iter().fold(0f32, |m, f| m.max(f[0].abs()));
        assert!(peak < 0.001, "alias at {peak}");
    }

    #[test]
    fn block_size_does_not_matter() {
        let small = convert(44_100, 48_000, 440.0, 100);
        let large = convert(44_100, 48_000, 440.0, 5000);
        assert!(small.len().abs_diff(large.len()) <= 1);
        assert!(small.iter().zip(&large).all(|(a, b)| (a[0] - b[0]).abs() < 1e-4));
    }
}
