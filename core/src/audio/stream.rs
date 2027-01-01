use super::pcm::PcmSpec;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodecInfo {
    pub name: &'static str,
    pub lossy: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamInfo {
    pub container: &'static str,
    pub codec: CodecInfo,
    pub spec: PcmSpec,
    pub total_frames: Option<u64>,
    pub bit_depth: Option<u16>,
    pub bitrate_bps: Option<u32>,
}

impl StreamInfo {
    pub fn duration_seconds(&self) -> Option<f64> {
        self.total_frames
            .map(|frames| frames as f64 / f64::from(self.spec.sample_rate))
    }
}
