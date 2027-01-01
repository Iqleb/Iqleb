use std::io::SeekFrom;

use super::error::CodecError;
use super::matroska::VorbisBlocks;
use super::packet::Packet;
use super::pipeline::{MuxSink, Muxer};
use super::plan::MuxerCaps;
use super::stream::{Codec, ContainerInfo, StreamInfo};
use crate::audio::{
    channel_mask, ogg_page, ogg_segments, CHANNEL_MASK_KEY, OGG_FIRST, OGG_LAST, OGG_MAX_SEGMENTS,
};

const SERIAL: u32 = 0x4951_4C42;
const STREAMINFO_BYTES: usize = 34;
const VORBIS_COMMENT: u8 = 4;
const LAST_BLOCK: u8 = 0x80;
const END_SLACK_SAMPLES: u64 = 4096;
const VENDOR: &str = "Iqleb";
const TOTAL_SAMPLES_MASK: u64 = (1 << 36) - 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioFile {
    Flac,
    Mp3,
    OggVorbis,
}

pub struct AudioFileMuxer {
    kind: AudioFile,
    caps: MuxerCaps,
    stream: Option<StreamInfo>,
    sequence: u32,
    page: Vec<Vec<u8>>,
    segments: usize,
    end_ticks: i64,
    info: [u8; STREAMINFO_BYTES],
    info_at: u64,
    samples: u64,
    vorbis: Option<VorbisBlocks>,
}

fn unsupported(text: &str) -> CodecError {
    CodecError::Unsupported(text.to_string())
}

fn comment_name(name: &str) -> String {
    match name {
        "date" => "DATE".to_string(),
        "album_artist" => "ALBUMARTIST".to_string(),
        other => other.to_ascii_uppercase(),
    }
}

fn vorbis_comment(metadata: &[(String, String)]) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend((VENDOR.len() as u32).to_le_bytes());
    body.extend(VENDOR.as_bytes());
    body.extend((metadata.len() as u32).to_le_bytes());
    for (name, value) in metadata {
        let entry = format!("{}={value}", comment_name(name));
        body.extend((entry.len() as u32).to_le_bytes());
        body.extend(entry.as_bytes());
    }
    body
}

fn labelled_mask(mut blocks: &[u8]) -> Option<u32> {
    loop {
        let (header, rest) = blocks.split_at_checked(4)?;
        let size = u32::from_be_bytes([0, header[1], header[2], header[3]]) as usize;
        let body = rest.get(..size)?;
        if header[0] & !LAST_BLOCK == VORBIS_COMMENT {
            return channel_mask(body);
        }
        blocks = &rest[size..];
    }
}

fn header_block(kind: u8, body: &[u8]) -> Vec<u8> {
    let mut block = vec![kind];
    block.extend(&(body.len() as u32).to_be_bytes()[1..]);
    block.extend(body);
    block
}

pub(super) fn xiph_headers(config: &[u8]) -> Option<[&[u8]; 3]> {
    let (&count, rest) = config.split_first()?;
    if count != 2 {
        return None;
    }
    let mut at = 0;
    let mut sizes = [0_usize; 2];
    for size in &mut sizes {
        loop {
            let byte = *rest.get(at)?;
            at += 1;
            *size += usize::from(byte);
            if byte != 255 {
                break;
            }
        }
    }
    let body = rest.get(at..)?;
    let first = body.get(..sizes[0])?;
    let second = body.get(sizes[0]..sizes[0] + sizes[1])?;
    let third = body.get(sizes[0] + sizes[1]..)?;
    Some([first, second, third])
}

fn streaminfo(config: &[u8]) -> Option<&[u8]> {
    config
        .strip_prefix(b"fLaC")
        .filter(|blocks| {
            blocks.len() >= 4 + STREAMINFO_BYTES
                && blocks[0] & !LAST_BLOCK == 0
                && blocks[1..4] == [0, 0, STREAMINFO_BYTES as u8]
        })
        .map(|blocks| &blocks[4..4 + STREAMINFO_BYTES])
}

pub(crate) struct CodedSound {
    pub channels: u16,
    pub sample_rate: u32,
    pub lossless_bits: Option<u8>,
}

pub(crate) fn coded_sound(stream: &StreamInfo) -> Option<CodedSound> {
    let config = &stream.config.codec_private;
    match stream.codec {
        Codec::Flac => {
            let info = streaminfo(config)?;
            let packed = u32::from_be_bytes([info[10], info[11], info[12], info[13]]);
            Some(CodedSound {
                channels: (packed >> 9 & 7) as u16 + 1,
                sample_rate: packed >> 12,
                lossless_bits: Some((packed >> 4 & 31) as u8 + 1),
            })
        }
        Codec::Alac => Some(CodedSound {
            channels: u16::from(*config.get(9)?),
            sample_rate: u32::from_be_bytes(config.get(20..24)?.try_into().ok()?),
            lossless_bits: Some(*config.get(5)?),
        }),
        Codec::Vorbis => {
            let ident = xiph_headers(config)?[0];
            Some(CodedSound {
                channels: u16::from(*ident.get(11)?),
                sample_rate: u32::from_le_bytes(ident.get(12..16)?.try_into().ok()?),
                lossless_bits: None,
            })
        }
        _ => stream.audio().map(|audio| CodedSound {
            channels: audio.channels.min(2),
            sample_rate: audio.sample_rate,
            lossless_bits: None,
        }),
    }
}

fn flac_frame_samples(frame: &[u8]) -> Option<u64> {
    let code = frame.get(2)? >> 4;
    let number_bytes = (frame.get(4)?.leading_ones() as usize).max(1);
    let after = 4 + number_bytes;
    Some(match code {
        1 => 192,
        2..=5 => 576 << (code - 2),
        6 => u64::from(*frame.get(after)?) + 1,
        7 => {
            u64::from(u16::from_be_bytes([
                *frame.get(after)?,
                *frame.get(after + 1)?,
            ])) + 1
        }
        8..=15 => 256 << (code - 8),
        _ => return None,
    })
}

fn declare_samples(info: &mut [u8; STREAMINFO_BYTES], samples: u64) -> bool {
    let mut field = [0; 8];
    field[3..].copy_from_slice(&info[13..18]);
    let declared = u64::from_be_bytes(field) & TOTAL_SAMPLES_MASK;
    if declared == 0 || declared == samples || samples > TOTAL_SAMPLES_MASK {
        return false;
    }
    let bytes = samples.to_be_bytes();
    info[13] = info[13] & 0xF0 | bytes[3];
    info[14..18].copy_from_slice(&bytes[4..]);
    info[18..].fill(0);
    true
}

impl AudioFileMuxer {
    pub fn new(kind: AudioFile) -> Self {
        Self {
            kind,
            caps: MuxerCaps {
                container: match kind {
                    AudioFile::Flac => "FLAC",
                    AudioFile::Mp3 => "MP3",
                    AudioFile::OggVorbis => "Ogg",
                },
                codecs: vec![match kind {
                    AudioFile::Flac => Codec::Flac,
                    AudioFile::Mp3 => Codec::Mp3,
                    AudioFile::OggVorbis => Codec::Vorbis,
                }],
                chapters: false,
                metadata: true,
                timed_text: false,
                audio_only: true,
            },
            stream: None,
            sequence: 0,
            page: Vec::new(),
            segments: 0,
            end_ticks: 0,
            info: [0; STREAMINFO_BYTES],
            info_at: 0,
            samples: 0,
            vorbis: None,
        }
    }

    fn emit(
        &mut self,
        sink: &mut dyn MuxSink,
        flags: u8,
        granule: Option<u64>,
    ) -> std::io::Result<()> {
        let packets: Vec<&[u8]> = self.page.iter().map(Vec::as_slice).collect();
        sink.write_all(&ogg_page(flags, granule, SERIAL, self.sequence, &packets))?;
        self.sequence += 1;
        self.page.clear();
        self.segments = 0;
        Ok(())
    }

    fn end_granule(&self) -> u64 {
        let Some(stream) = &self.stream else {
            return 0;
        };
        let rate = stream
            .audio()
            .map_or(0, |audio| u64::from(audio.sample_rate));
        let micros = stream.timebase.to_micros(self.end_ticks).max(0) as u64;
        micros * rate / 1_000_000 + END_SLACK_SAMPLES
    }

    fn page_granule(&self) -> u64 {
        if self.vorbis.is_some() {
            self.samples
        } else {
            self.end_granule()
        }
    }
}

impl Muxer for AudioFileMuxer {
    fn caps(&self) -> &MuxerCaps {
        &self.caps
    }

    fn begin(&mut self, sink: &mut dyn MuxSink, output: &ContainerInfo) -> Result<(), CodecError> {
        let stream = output
            .streams
            .first()
            .ok_or_else(|| unsupported("no audio stream was selected"))?;
        let config = &stream.config.codec_private;
        match self.kind {
            AudioFile::Mp3 => {}
            AudioFile::Flac => {
                let info = streaminfo(config)
                    .ok_or_else(|| unsupported("the FLAC stream has no STREAMINFO block"))?;
                let mut metadata = output.metadata.clone();
                if let Some(mask) = config.get(4..).and_then(labelled_mask) {
                    metadata.push((CHANNEL_MASK_KEY.to_owned(), format!("{mask:#x}")));
                }
                sink.write_all(b"fLaC")?;
                self.info.copy_from_slice(info);
                self.info_at = sink.stream_position()? + 4;
                sink.write_all(&header_block(0, info))?;
                sink.write_all(&header_block(
                    VORBIS_COMMENT | LAST_BLOCK,
                    &vorbis_comment(&metadata),
                ))?;
            }
            AudioFile::OggVorbis => {
                let [ident, comment, setup] = xiph_headers(config)
                    .ok_or_else(|| unsupported("the Vorbis stream has no three headers"))?;
                if ogg_segments(comment.len()) + ogg_segments(setup.len()) > OGG_MAX_SEGMENTS {
                    return Err(unsupported("the Vorbis headers do not fit one Ogg page"));
                }
                self.page.push(ident.to_vec());
                self.emit(sink, OGG_FIRST, Some(0))?;
                self.page.push(comment.to_vec());
                self.page.push(setup.to_vec());
                self.emit(sink, 0, Some(0))?;
                self.vorbis = VorbisBlocks::decoded(config);
            }
        }
        self.stream = Some(stream.clone());
        Ok(())
    }

    fn write_packet(&mut self, sink: &mut dyn MuxSink, packet: &Packet) -> Result<(), CodecError> {
        if self.kind == AudioFile::Flac {
            self.samples += flac_frame_samples(&packet.data)
                .ok_or_else(|| unsupported("a FLAC frame has no block size"))?;
        }
        if self.kind != AudioFile::OggVorbis {
            sink.write_all(&packet.data)?;
            return Ok(());
        }
        let needed = ogg_segments(packet.data.len());
        if needed > OGG_MAX_SEGMENTS {
            return Err(unsupported("a Vorbis packet does not fit one Ogg page"));
        }
        if self.segments + needed > OGG_MAX_SEGMENTS {
            let granule = self.page_granule();
            self.emit(sink, 0, Some(granule))?;
        }
        self.segments += needed;
        self.page.push(packet.data.clone());
        if let Some(vorbis) = &self.vorbis {
            self.samples += u64::from(vorbis.samples(&packet.data));
        }
        let start = packet.pts.or(packet.dts).unwrap_or(0);
        let ticks = i64::try_from(packet.duration).unwrap_or(0);
        self.end_ticks = self.end_ticks.max(start.saturating_add(ticks));
        Ok(())
    }

    fn finish(&mut self, sink: &mut dyn MuxSink) -> Result<(), CodecError> {
        if self.kind == AudioFile::OggVorbis {
            let granule = self.page_granule();
            self.emit(sink, OGG_LAST, Some(granule))?;
        }
        if self.kind == AudioFile::Flac && declare_samples(&mut self.info, self.samples) {
            sink.seek(SeekFrom::Start(self.info_at))?;
            sink.write_all(&self.info)?;
            sink.seek(SeekFrom::End(0))?;
        }
        Ok(())
    }

    fn working_set_bytes(&self) -> usize {
        self.page.iter().map(Vec::capacity).sum()
    }
}
