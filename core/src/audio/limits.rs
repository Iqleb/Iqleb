use std::path::Path;

use super::error::Refusal;
use super::metadata::AudioTags;
use super::pcm::{PcmSpec, MAX_SAMPLE_RATE, MIN_SAMPLE_RATE};
use super::stream::StreamInfo;

pub const MAX_DURATION_SECONDS: u64 = 24 * 60 * 60;
pub const MAX_TOTAL_SAMPLES: u64 = 1 << 33;
pub const MAX_CHANNELS: u16 = 32;
pub const MAX_TAG_BYTES: usize = 1 << 20;
pub const MAX_ART_BYTES: usize = 16 << 20;
pub const MAX_OUTPUT_BYTES: u64 = 32 << 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioLimits {
    pub max_duration_seconds: u64,
    pub max_total_samples: u64,
    pub max_channels: u16,
    pub max_tag_bytes: usize,
    pub max_art_bytes: usize,
    pub max_output_bytes: u64,
    pub memory_bytes: Option<usize>,
}

impl Default for AudioLimits {
    fn default() -> Self {
        Self {
            max_duration_seconds: MAX_DURATION_SECONDS,
            max_total_samples: MAX_TOTAL_SAMPLES,
            max_channels: MAX_CHANNELS,
            max_tag_bytes: MAX_TAG_BYTES,
            max_art_bytes: MAX_ART_BYTES,
            max_output_bytes: MAX_OUTPUT_BYTES,
            memory_bytes: None,
        }
    }
}

impl AudioLimits {
    pub(crate) fn check_declared(
        &self,
        path: &Path,
        info: &StreamInfo,
        tags: &AudioTags,
    ) -> Result<(), Refusal> {
        let path = path.display().to_string();
        let rate = info.spec.sample_rate;
        if !(MIN_SAMPLE_RATE..=MAX_SAMPLE_RATE).contains(&rate) {
            return Err(Refusal::SampleRate { path, rate });
        }
        let channels = info.spec.layout.channels();
        if channels > self.max_channels {
            return Err(Refusal::Channels {
                path,
                channels,
                limit: self.max_channels,
            });
        }
        if let Some(frames) = info.total_frames {
            self.check_extent(&path, &info.spec, frames)?;
        }
        if tags.text_bytes() > self.max_tag_bytes {
            return Err(Refusal::TagBytes {
                path,
                bytes: tags.text_bytes(),
                limit: self.max_tag_bytes,
            });
        }
        if tags.art_bytes() > self.max_art_bytes {
            return Err(Refusal::ArtBytes {
                path,
                bytes: tags.art_bytes(),
                limit: self.max_art_bytes,
            });
        }
        Ok(())
    }

    pub(crate) fn check_extent(
        &self,
        path: &str,
        spec: &PcmSpec,
        frames: u64,
    ) -> Result<(), Refusal> {
        let rate = u64::from(spec.sample_rate);
        if u128::from(frames) > u128::from(self.max_duration_seconds) * u128::from(rate) {
            return Err(Refusal::Duration {
                path: path.to_string(),
                seconds: frames.div_ceil(rate),
                limit_seconds: self.max_duration_seconds,
            });
        }
        let samples = u128::from(frames) * spec.channels() as u128;
        if samples > u128::from(self.max_total_samples) {
            return Err(Refusal::TotalSamples {
                path: path.to_string(),
                samples: u64::try_from(samples).unwrap_or(u64::MAX),
                limit: self.max_total_samples,
            });
        }
        Ok(())
    }
}
