//! Writes 16 bit stereo WAV files piece by piece, so that a song never lies in memory as a whole.

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

use super::RATE;
use crate::rng::Rng;

pub const BLOCK: usize = 1024;

pub fn write(path: &Path, frames: u64, mut fill: impl FnMut(&mut [f32], &mut [f32])) -> io::Result<()> {
    let mut out = BufWriter::with_capacity(1 << 18, File::create(path)?);
    out.write_all(&header(frames))?;
    let mut noise = Rng::new(frames);
    let (mut left, mut right) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    let mut rest = frames;
    while rest > 0 {
        let count = rest.min(BLOCK as u64) as usize;
        fill(&mut left[..count], &mut right[..count]);
        for (l, r) in left[..count].iter().zip(&right[..count]) {
            out.write_all(&sample(*l, &mut noise).to_le_bytes())?;
            out.write_all(&sample(*r, &mut noise).to_le_bytes())?;
        }
        rest -= count as u64;
    }
    out.into_inner().map_err(|e| e.into_error())?.sync_all()
}

/// Triangular dither of one step keeps slow fades smooth at 16 bit.
fn sample(value: f32, noise: &mut Rng) -> i16 {
    let bits = noise.next();
    let dither = ((bits & 0xFFFF) as f32 - ((bits >> 16) & 0xFFFF) as f32) / 65_536.0;
    (value * 32_767.0 + dither).round() as i16
}

fn header(frames: u64) -> [u8; 44] {
    let bytes = (frames * 4) as u32;
    let mut h = [0u8; 44];
    h[..4].copy_from_slice(b"RIFF");
    h[4..8].copy_from_slice(&(bytes + 36).to_le_bytes());
    h[8..16].copy_from_slice(b"WAVEfmt ");
    h[16..20].copy_from_slice(&16u32.to_le_bytes());
    h[20..22].copy_from_slice(&1u16.to_le_bytes()); // PCM
    h[22..24].copy_from_slice(&2u16.to_le_bytes());
    h[24..28].copy_from_slice(&RATE.to_le_bytes());
    h[28..32].copy_from_slice(&(RATE * 4).to_le_bytes());
    h[32..34].copy_from_slice(&4u16.to_le_bytes());
    h[34..36].copy_from_slice(&16u16.to_le_bytes());
    h[36..40].copy_from_slice(b"data");
    h[40..].copy_from_slice(&bytes.to_le_bytes());
    h
}
