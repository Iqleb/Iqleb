use super::pcm::{ChannelLayout, PcmChunk, PcmSpec, SampleFormat};
use super::resample::Resampler;

pub(super) struct Transform {
    source: PcmSpec,
    target: PcmSpec,
    resampler: Option<Resampler>,
}

impl Transform {
    pub fn new(source: PcmSpec, target: PcmSpec) -> Self {
        let resampler = (source.sample_rate != target.sample_rate)
            .then(|| Resampler::new(source.sample_rate, target.sample_rate, target.channels()));
        Self {
            source,
            target,
            resampler,
        }
    }

    pub fn is_identity(&self) -> bool {
        self.source == self.target
    }

    pub fn state_bytes(&self) -> usize {
        self.resampler.as_ref().map_or(0, Resampler::state_bytes)
    }

    pub fn apply(&mut self, chunk: PcmChunk) -> Option<PcmChunk> {
        if self.is_identity() {
            return Some(chunk);
        }
        let samples = remix(unpack(&chunk), self.source.layout, self.target.layout);
        let samples = match &mut self.resampler {
            Some(resampler) => resampler.push(&samples),
            None => samples,
        };
        self.pack(&samples)
    }

    pub fn finish(&mut self) -> Option<PcmChunk> {
        let samples = self.resampler.as_mut()?.finish();
        self.pack(&samples)
    }

    fn pack(&self, samples: &[f64]) -> Option<PcmChunk> {
        (!samples.is_empty())
            .then(|| PcmChunk::new(self.target, pack(self.target.format, samples)))
            .flatten()
    }
}

fn remix(mut samples: Vec<f64>, from: ChannelLayout, to: ChannelLayout) -> Vec<f64> {
    match (from.channels(), to.channels()) {
        (1, 2) => samples
            .iter()
            .flat_map(|sample| [*sample, *sample])
            .collect(),
        (2, 1) => samples
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| (pair[0] + pair[1]) / 2.0)
            .collect(),
        (7, 7) if from != to => {
            for frame in samples.as_chunks_mut::<7>().0 {
                if to.is_six_one_side() {
                    frame[4..].rotate_right(1);
                } else {
                    frame[4..].rotate_left(1);
                }
            }
            samples
        }
        _ => samples,
    }
}

fn unpack(chunk: &PcmChunk) -> Vec<f64> {
    let bytes = chunk.bytes();
    match chunk.spec().format {
        SampleFormat::U8 => bytes
            .iter()
            .map(|b| (f64::from(*b) - 128.0) / 128.0)
            .collect(),
        SampleFormat::S16 => bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| f64::from(i16::from_le_bytes([b[0], b[1]])) / 32_768.0)
            .collect(),
        SampleFormat::S24 => bytes
            .as_chunks::<3>()
            .0
            .iter()
            .map(|b| f64::from(i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) / 8_388_608.0)
            .collect(),
        SampleFormat::S32 => bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f64::from(i32::from_le_bytes([b[0], b[1], b[2], b[3]])) / 2_147_483_648.0)
            .collect(),
        SampleFormat::F32 => bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f64::from(f32::from_le_bytes([b[0], b[1], b[2], b[3]])))
            .collect(),
        SampleFormat::F64 => bytes
            .as_chunks::<8>()
            .0
            .iter()
            .map(|b| f64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
            .collect(),
    }
}

fn scaled(sample: f64, bits: u32) -> i32 {
    let scale = f64::from(1_u32 << (bits - 1));
    (sample * scale).round().clamp(-scale, scale - 1.0) as i32
}

fn pack(format: SampleFormat, samples: &[f64]) -> Vec<u8> {
    let mut out = Vec::new();
    for sample in samples {
        match format {
            SampleFormat::U8 => out.push((scaled(*sample, 8) + 128) as u8),
            SampleFormat::S16 => out.extend((scaled(*sample, 16) as i16).to_le_bytes()),
            SampleFormat::S24 => out.extend(&scaled(*sample, 24).to_le_bytes()[..3]),
            SampleFormat::S32 => out.extend(scaled(*sample, 32).to_le_bytes()),
            SampleFormat::F32 => out.extend((*sample as f32).to_le_bytes()),
            SampleFormat::F64 => out.extend(sample.to_le_bytes()),
        }
    }
    out
}
