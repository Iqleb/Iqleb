use std::path::Path;

use super::error::{CodecError, Refusal, StructureLimit};
use super::stream::ContainerInfo;
use super::timestamp::MICROS_PER_SECOND;

pub const MAX_DURATION_SECONDS: u64 = 24 * 60 * 60;
pub const MAX_WIDTH: u32 = 16_384;
pub const MAX_HEIGHT: u32 = 16_384;
pub const MAX_PACKETS: u64 = 1 << 26;
pub const MAX_PACKET_BYTES: usize = 128 << 20;
pub const MAX_ELEMENTS: u64 = 1 << 24;
pub const MAX_NESTING_DEPTH: u32 = 32;
pub const MAX_OUTPUT_BYTES: u64 = 64 << 30;
pub const QUEUE_PACKETS: usize = 4096;
pub const QUEUE_BYTES: usize = 256 << 20;
pub const MAX_STREAMS: usize = 64;
pub const MAX_CHANNELS: u16 = 256;
pub const MAX_RESYNC_BYTES: u64 = 16 << 20;
pub const MAX_PROBE_BYTES: u64 = 64 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoLimits {
    pub max_duration_seconds: u64,
    pub max_width: u32,
    pub max_height: u32,
    pub max_packets: u64,
    pub max_packet_bytes: usize,
    pub max_elements: u64,
    pub max_nesting_depth: u32,
    pub max_output_bytes: u64,
    pub queue_packets: usize,
    pub queue_bytes: usize,
    pub max_streams: usize,
    pub max_channels: u16,
    pub max_resync_bytes: u64,
    pub max_probe_bytes: u64,
    pub memory_bytes: Option<usize>,
}

impl Default for VideoLimits {
    fn default() -> Self {
        Self {
            max_duration_seconds: MAX_DURATION_SECONDS,
            max_width: MAX_WIDTH,
            max_height: MAX_HEIGHT,
            max_packets: MAX_PACKETS,
            max_packet_bytes: MAX_PACKET_BYTES,
            max_elements: MAX_ELEMENTS,
            max_nesting_depth: MAX_NESTING_DEPTH,
            max_output_bytes: MAX_OUTPUT_BYTES,
            queue_packets: QUEUE_PACKETS,
            queue_bytes: QUEUE_BYTES,
            max_streams: MAX_STREAMS,
            max_channels: MAX_CHANNELS,
            max_resync_bytes: MAX_RESYNC_BYTES,
            max_probe_bytes: MAX_PROBE_BYTES,
            memory_bytes: None,
        }
    }
}

impl VideoLimits {
    pub(crate) fn check_declared(&self, path: &Path, info: &ContainerInfo) -> Result<(), Refusal> {
        let path = path.display().to_string();
        if let Some(micros) = info.duration_micros {
            self.check_duration(&path, micros)?;
        }
        for video in info.streams.iter().filter_map(|stream| stream.video()) {
            if video.width > self.max_width || video.height > self.max_height {
                return Err(Refusal::Resolution {
                    path,
                    width: video.width,
                    height: video.height,
                    limit_width: self.max_width,
                    limit_height: self.max_height,
                });
            }
        }
        for audio in info.streams.iter().filter_map(|stream| stream.audio()) {
            if audio.channels > self.max_channels {
                return Err(Refusal::Channels {
                    path,
                    channels: audio.channels,
                    limit: self.max_channels,
                });
            }
        }
        let declared = info
            .declared_packets
            .into_iter()
            .chain(
                info.streams
                    .iter()
                    .filter_map(|stream| stream.declared_packets),
            )
            .max();
        if declared.is_some_and(|packets| packets > self.max_packets) {
            return Err(Refusal::Packets {
                path,
                limit: self.max_packets,
            });
        }
        if info.elements > self.max_elements {
            return Err(Refusal::Elements {
                path,
                limit: self.max_elements,
            });
        }
        if info.nesting_depth > self.max_nesting_depth {
            return Err(Refusal::Nesting {
                path,
                limit: self.max_nesting_depth,
            });
        }
        Ok(())
    }

    pub(super) fn check_duration(&self, path: &str, micros: u64) -> Result<(), Refusal> {
        if micros > self.max_duration_seconds.saturating_mul(MICROS_PER_SECOND) {
            return Err(Refusal::Duration {
                path: path.to_string(),
                seconds: micros.div_ceil(MICROS_PER_SECOND),
                limit_seconds: self.max_duration_seconds,
            });
        }
        Ok(())
    }

    pub(super) fn check_packet(
        &self,
        path: &str,
        packets: u64,
        bytes: usize,
    ) -> Result<(), Refusal> {
        if packets > self.max_packets {
            return Err(Refusal::Packets {
                path: path.to_string(),
                limit: self.max_packets,
            });
        }
        if bytes > self.max_packet_bytes {
            return Err(Refusal::PacketBytes {
                path: path.to_string(),
                bytes,
                limit: self.max_packet_bytes,
            });
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy)]
pub struct StructureGuard {
    max_elements: u64,
    max_depth: u32,
    elements: u64,
    depth: u32,
    deepest: u32,
}

impl StructureGuard {
    pub fn new(limits: &VideoLimits) -> Self {
        Self {
            max_elements: limits.max_elements,
            max_depth: limits.max_nesting_depth,
            elements: 0,
            depth: 0,
            deepest: 0,
        }
    }

    pub fn element(&mut self) -> Result<(), CodecError> {
        self.elements += 1;
        if self.elements > self.max_elements {
            return Err(CodecError::Limit(StructureLimit::Elements(
                self.max_elements,
            )));
        }
        Ok(())
    }

    pub fn enter(&mut self) -> Result<(), CodecError> {
        self.element()?;
        self.depth += 1;
        self.deepest = self.deepest.max(self.depth);
        if self.depth > self.max_depth {
            return Err(CodecError::Limit(StructureLimit::Depth(self.max_depth)));
        }
        Ok(())
    }

    pub fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    pub fn elements(&self) -> u64 {
        self.elements
    }

    pub fn deepest(&self) -> u32 {
        self.deepest
    }
}
