//! Integer PCM in memory, and the exact float reference made from it.

#[derive(Clone, Debug, PartialEq)]
pub struct Pcm {
    pub rate: u32,
    pub bits: u16,
    pub channels: u16,
    /// Interleaved, in the range of `bits`.
    pub samples: Vec<i32>,
}

impl Pcm {
    pub fn frames(&self) -> usize {
        self.samples.len() / usize::from(self.channels)
    }

    pub fn slice(&self, from: usize, to: usize) -> Pcm {
        let c = usize::from(self.channels);
        Pcm { samples: self.samples[from * c..to * c].to_vec(), ..*self }
    }

    /// What the integers mean, in -1..1. Exact: f32 holds every 24-bit integer.
    pub fn to_f32(&self) -> Vec<f32> {
        let scale = 1.0 / (1u32 << (self.bits - 1)) as f32;
        self.samples.iter().map(|&s| s as f32 * scale).collect()
    }

    /// Always interleaved stereo; mono is put on both sides.
    pub fn to_stereo_f32(&self) -> Vec<f32> {
        let own = self.to_f32();
        if self.channels == 2 { own } else { own.iter().flat_map(|&s| [s, s]).collect() }
    }

    /// One vector per channel, for encoders that want them apart.
    pub fn planes(&self) -> Vec<Vec<f32>> {
        let own = self.to_f32();
        let c = usize::from(self.channels);
        (0..c).map(|k| own.iter().skip(k).step_by(c).copied().collect()).collect()
    }
}

pub fn f32_bytes(samples: &[f32]) -> Vec<u8> {
    samples.iter().flat_map(|s| s.to_le_bytes()).collect()
}

pub fn f32_from_bytes(bytes: &[u8]) -> Vec<f32> {
    bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_is_exact_and_mono_goes_to_both_sides() {
        let pcm = Pcm { rate: 48_000, bits: 24, channels: 1, samples: vec![-8_388_608, 8_388_607, 1] };
        let stereo = pcm.to_stereo_f32();
        assert_eq!(stereo[0], -1.0);
        assert_eq!(stereo[2], stereo[3]);
        assert_eq!(stereo[2] * 8_388_608.0, 8_388_607.0);
        assert_eq!(stereo[4] * 8_388_608.0, 1.0);
        assert_eq!(f32_from_bytes(&f32_bytes(&stereo)), stereo);
    }
}
