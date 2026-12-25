//! Loudness outline of a song, shown in the seek bar.

use std::path::Path;

use super::decoder::{self, DecodeError};

pub const BARS: usize = 240;

/// Returns `BARS` values from 0 to 255.
pub fn compute(path: &Path) -> Result<Vec<u8>, DecodeError> {
    // First gather one RMS value per block, as the exact length is only known
    // at the end, then reduce those to the final number of bars.
    const BLOCK: usize = 1024;
    let mut blocks = Vec::new();
    let (mut sum, mut count) = (0f32, 0usize);
    decoder::decode_all(path, |frames| {
        for [l, r] in frames {
            sum += (l * l + r * r) * 0.5;
            count += 1;
            if count == BLOCK {
                blocks.push((sum / BLOCK as f32).sqrt());
                (sum, count) = (0.0, 0);
            }
        }
    })?;
    if blocks.is_empty() {
        return Ok(vec![0; BARS]);
    }
    let bars: Vec<f32> = (0..BARS)
        .map(|i| {
            let start = i * blocks.len() / BARS;
            let end = ((i + 1) * blocks.len() / BARS).max(start + 1).min(blocks.len());
            let part = &blocks[start.min(blocks.len() - 1)..end];
            part.iter().sum::<f32>() / part.len() as f32
        })
        .collect();
    let peak = bars.iter().copied().fold(1e-6, f32::max);
    // A gentle curve keeps quiet passages visible.
    Ok(bars.iter().map(|b| ((b / peak).powf(0.8) * 255.0) as u8).collect())
}
