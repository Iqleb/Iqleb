use std::fs::File;
use std::io::{BufReader, ErrorKind, Read, Seek, SeekFrom};

use super::bytes::damaged;
use super::error::CodecError;
use super::g711::{alaw_decode, mulaw_decode};
use super::metadata::AudioTags;
use super::pcm::{PcmChunk, CHUNK_SAMPLES};
use super::pipeline::PcmDecoder;
use super::stream::StreamInfo;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Conversion {
    Native,
    SwapBytes,
    FlipSign,
    MuLaw,
    ALaw,
}

pub struct RawDecoder {
    info: StreamInfo,
    tags: AudioTags,
    file: BufReader<File>,
    remaining: u64,
    conversion: Conversion,
}

impl RawDecoder {
    pub(super) fn new(
        info: StreamInfo,
        tags: AudioTags,
        mut file: BufReader<File>,
        data_start: u64,
        conversion: Conversion,
    ) -> Result<Self, CodecError> {
        file.seek(SeekFrom::Start(data_start))?;
        let remaining = info.total_frames.unwrap_or(0);
        Ok(Self {
            info,
            tags,
            file,
            remaining,
            conversion,
        })
    }
}

impl PcmDecoder for RawDecoder {
    fn info(&self) -> &StreamInfo {
        &self.info
    }

    fn tags(&self) -> &AudioTags {
        &self.tags
    }

    fn next_chunk(&mut self, max_frames: usize) -> Result<Option<PcmChunk>, CodecError> {
        if self.remaining == 0 {
            return Ok(None);
        }
        let spec = self.info.spec;
        let frames = self
            .remaining
            .min(max_frames as u64)
            .min((CHUNK_SAMPLES / spec.channels()) as u64) as usize;
        let companded = matches!(self.conversion, Conversion::MuLaw | Conversion::ALaw);
        let stored = if companded {
            spec.channels()
        } else {
            spec.frame_bytes()
        };
        let mut data = vec![0; (frames * stored).min(CHUNK_SAMPLES * 8)];
        self.file.read_exact(&mut data).map_err(|error| {
            if error.kind() == ErrorKind::UnexpectedEof {
                damaged("the file ends before the audio data it declares")
            } else {
                error.into()
            }
        })?;
        match self.conversion {
            Conversion::Native => {}
            Conversion::SwapBytes => data
                .chunks_exact_mut(spec.format.bytes())
                .for_each(<[u8]>::reverse),
            Conversion::FlipSign => data.iter_mut().for_each(|byte| *byte ^= 0x80),
            Conversion::MuLaw => data = expand(&data, mulaw_decode),
            Conversion::ALaw => data = expand(&data, alaw_decode),
        }
        self.remaining -= frames as u64;
        Ok(PcmChunk::new(spec, data))
    }

    fn working_set_bytes(&self) -> usize {
        let companded = matches!(self.conversion, Conversion::MuLaw | Conversion::ALaw);
        CHUNK_SAMPLES * (self.info.spec.format.bytes() + usize::from(companded))
    }
}

fn expand(codes: &[u8], decode: fn(u8) -> i16) -> Vec<u8> {
    codes
        .iter()
        .flat_map(|code| decode(*code).to_le_bytes())
        .collect()
}
