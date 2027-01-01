use std::io::SeekFrom;

use super::super::bytes::damaged;
use super::super::error::CodecError;
use super::super::metadata::{AudioTags, TagContainer};
use super::super::options::{EncoderCaps, Quality, QualitySupport, SampleRates};
use super::super::pcm::{PcmChunk, PcmSpec, SampleFormat};
use super::super::pipeline::{OutputSink, PcmEncoder};
use super::super::stream::CodecInfo;
use super::super::tag_text::number_text;

const FLOAT: u32 = 1;
const LITTLE_ENDIAN: u32 = 2;
const UNKNOWN_SIZE: i64 = -1;

pub struct CafEncoder {
    caps: EncoderCaps,
    spec: Option<PcmSpec>,
    size_at: u64,
    data_bytes: u64,
    scratch: Vec<u8>,
}

impl Default for CafEncoder {
    fn default() -> Self {
        Self {
            caps: EncoderCaps {
                codec: CodecInfo {
                    name: "CAF",
                    lossy: false,
                },
                sample_rates: SampleRates::ANY,
                max_channels: 32,
                formats: &[
                    SampleFormat::U8,
                    SampleFormat::S16,
                    SampleFormat::S24,
                    SampleFormat::S32,
                    SampleFormat::F32,
                    SampleFormat::F64,
                ],
                quality: QualitySupport::NONE,
                tags: TagContainer::Caf,
            },
            spec: None,
            size_at: 0,
            data_bytes: 0,
            scratch: Vec::new(),
        }
    }
}

fn push_chunk(out: &mut Vec<u8>, kind: &[u8; 4], size: i64, body: &[u8]) {
    out.extend(kind);
    out.extend(size.to_be_bytes());
    out.extend(body);
}

fn info_chunk(tags: &AudioTags) -> Vec<u8> {
    let mut entries: Vec<(&str, String)> = Vec::new();
    let mut push = |key, value: Option<String>| entries.extend(value.map(|value| (key, value)));
    push("title", tags.title.clone());
    push("artist", tags.artist.clone());
    push("album", tags.album.clone());
    push("genre", tags.genre.clone());
    push("comments", tags.comment.clone());
    push("year", tags.year.map(|year| year.to_string()));
    push("track number", tags.track.as_ref().map(number_text));
    let mut body = (entries.len() as u32).to_be_bytes().to_vec();
    for (key, value) in entries {
        body.extend(key.as_bytes());
        body.push(0);
        body.extend(value.as_bytes());
        body.push(0);
    }
    body
}

impl PcmEncoder for CafEncoder {
    fn caps(&self) -> &EncoderCaps {
        &self.caps
    }

    fn begin(
        &mut self,
        sink: &mut dyn OutputSink,
        spec: &PcmSpec,
        _quality: Option<Quality>,
        tags: &AudioTags,
    ) -> Result<(), CodecError> {
        let float = matches!(spec.format, SampleFormat::F32 | SampleFormat::F64);
        let mut desc = f64::from(spec.sample_rate).to_be_bytes().to_vec();
        desc.extend(b"lpcm");
        desc.extend((LITTLE_ENDIAN | if float { FLOAT } else { 0 }).to_be_bytes());
        desc.extend((spec.frame_bytes() as u32).to_be_bytes());
        desc.extend(1_u32.to_be_bytes());
        desc.extend(u32::from(spec.layout.channels()).to_be_bytes());
        desc.extend(u32::from(spec.format.bits()).to_be_bytes());
        let mut head = b"caff\0\x01\0\0".to_vec();
        push_chunk(&mut head, b"desc", desc.len() as i64, &desc);
        if tags.count() > 0 {
            let info = info_chunk(tags);
            push_chunk(&mut head, b"info", info.len() as i64, &info);
        }
        let start = sink.stream_position()?;
        self.size_at = start + head.len() as u64 + 4;
        push_chunk(&mut head, b"data", UNKNOWN_SIZE, &[0; 4]);
        sink.write_all(&head)?;
        self.spec = Some(*spec);
        self.data_bytes = 0;
        Ok(())
    }

    fn write(&mut self, sink: &mut dyn OutputSink, chunk: &PcmChunk) -> Result<(), CodecError> {
        self.scratch.clear();
        self.scratch.extend(chunk.bytes());
        if chunk.spec().format == SampleFormat::U8 {
            self.scratch.iter_mut().for_each(|byte| *byte ^= 0x80);
        }
        sink.write_all(&self.scratch)?;
        self.data_bytes += self.scratch.len() as u64;
        Ok(())
    }

    fn finish(&mut self, sink: &mut dyn OutputSink) -> Result<(), CodecError> {
        if self.spec.is_none() {
            return Err(damaged("the encoder was not started"));
        }
        sink.seek(SeekFrom::Start(self.size_at))?;
        sink.write_all(&((self.data_bytes + 4) as i64).to_be_bytes())?;
        sink.seek(SeekFrom::End(0))?;
        Ok(())
    }

    fn working_set_bytes(&self) -> usize {
        self.scratch.capacity()
    }
}
