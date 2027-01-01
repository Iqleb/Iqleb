use std::fs::File;
use std::io::{BufReader, Read, SeekFrom};
use std::path::Path;

use super::bytes::{damaged, text, unsupported, Bytes, MAX_TEXT_CHUNK};
use super::error::CodecError;
use super::g711::{alaw_encode, mulaw_encode};
use super::metadata::{AudioTags, TagContainer};
use super::options::{AuEncoding, EncoderCaps, Quality, QualitySupport, SampleRates};
use super::pcm::{ChannelLayout, PcmChunk, PcmSpec, SampleFormat};
use super::pipeline::{OutputSink, PcmEncoder};
use super::raw::{Conversion, RawDecoder};
use super::stream::{CodecInfo, StreamInfo};
use super::tag_text::{number_of, number_text, year};

const MAGIC: [u8; 4] = *b".snd";
const HEADER_BYTES: u64 = 24;
const UNKNOWN_SIZE: u32 = 0xFFFF_FFFF;
const MAX_DATA: u64 = UNKNOWN_SIZE as u64 - 1;
const MULAW: u32 = 1;
const ALAW: u32 = 27;

const PCM_FORMATS: [SampleFormat; 6] = [
    SampleFormat::U8,
    SampleFormat::S16,
    SampleFormat::S24,
    SampleFormat::S32,
    SampleFormat::F32,
    SampleFormat::F64,
];

struct Encoding {
    format: SampleFormat,
    conversion: Conversion,
    stored_bytes: usize,
    codec: CodecInfo,
    bit_depth: u16,
}

fn encoding_of(code: u32) -> Result<Encoding, CodecError> {
    let linear = |format: SampleFormat, conversion| Encoding {
        format,
        conversion,
        stored_bytes: format.bytes(),
        codec: CodecInfo {
            name: "PCM",
            lossy: false,
        },
        bit_depth: format.bits(),
    };
    let companded = |name, conversion| Encoding {
        format: SampleFormat::S16,
        conversion,
        stored_bytes: 1,
        codec: CodecInfo { name, lossy: true },
        bit_depth: 8,
    };
    Ok(match code {
        MULAW => companded("G.711 µ-law", Conversion::MuLaw),
        2 => linear(SampleFormat::U8, Conversion::FlipSign),
        3 => linear(SampleFormat::S16, Conversion::SwapBytes),
        4 => linear(SampleFormat::S24, Conversion::SwapBytes),
        5 => linear(SampleFormat::S32, Conversion::SwapBytes),
        6 => linear(SampleFormat::F32, Conversion::SwapBytes),
        7 => linear(SampleFormat::F64, Conversion::SwapBytes),
        ALAW => companded("G.711 A-law", Conversion::ALaw),
        23 => return Err(unsupported("G.721 ADPCM audio in an AU file")),
        24 => return Err(unsupported("G.722 ADPCM audio in an AU file")),
        25 => return Err(unsupported("G.723 3-bit ADPCM audio in an AU file")),
        26 => return Err(unsupported("G.723 5-bit ADPCM audio in an AU file")),
        other => return Err(unsupported(format!("AU encoding {other}"))),
    })
}

fn fill(slot: &mut Option<String>, value: &str) -> bool {
    slot.get_or_insert_with(|| value.to_string());
    true
}

fn annotation(body: &[u8]) -> AudioTags {
    let mut tags = AudioTags::default();
    let Some(content) = text(body) else {
        return tags;
    };
    let mut track = None;
    let mut keyed = false;
    for line in content.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        if value.is_empty() {
            continue;
        }
        keyed |= match key.trim().to_ascii_uppercase().as_str() {
            "TITLE" => fill(&mut tags.title, value),
            "ARTIST" => fill(&mut tags.artist, value),
            "ALBUM" => fill(&mut tags.album, value),
            "GENRE" => fill(&mut tags.genre, value),
            "COMMENT" => fill(&mut tags.comment, value),
            "DATE" | "YEAR" => {
                tags.year = tags.year.or_else(|| year(value));
                tags.year.is_some()
            }
            "TRACK" => {
                track = track.or_else(|| number_of(value));
                track.is_some()
            }
            "TRACKNUMBER" => {
                tags.track = tags.track.or_else(|| number_of(value));
                tags.track.is_some()
            }
            _ => false,
        };
    }
    tags.track = tags.track.or(track);
    if !keyed {
        tags.comment = Some(content);
    }
    tags
}

pub fn open_au(path: &Path) -> Result<RawDecoder, CodecError> {
    let file = File::open(path)?;
    let len = file.metadata()?.len();
    let mut file = BufReader::new(file);
    let mut head = [0; HEADER_BYTES as usize];
    file.read_exact(&mut head)
        .map_err(|_| damaged("the file is too short to be an AU file"))?;
    let mut fields = Bytes::new(&head);
    if fields.array::<4>()? != MAGIC {
        return Err(damaged("the file does not start with the .snd marker"));
    }
    let offset = u64::from(fields.u32_be()?);
    let declared = fields.u32_be()?;
    let encoding = encoding_of(fields.u32_be()?)?;
    let rate = fields.u32_be()?;
    let channels = fields.u32_be()?;
    if offset < HEADER_BYTES {
        return Err(damaged("the data offset lies inside the AU header"));
    }
    if offset > len {
        return Err(damaged("the data offset lies past the end of the file"));
    }
    let layout = u16::try_from(channels)
        .ok()
        .and_then(ChannelLayout::new)
        .ok_or_else(|| damaged(format!("the file declares {channels} channels")))?;
    let available = len - offset;
    let bytes = match declared {
        UNKNOWN_SIZE => available,
        size if u64::from(size) > available => {
            return Err(damaged(format!(
                "the data declares {size} bytes but the file ends after {available}"
            )))
        }
        size => u64::from(size),
    };
    let mut notes = vec![0; (offset - HEADER_BYTES).min(MAX_TEXT_CHUNK) as usize];
    file.read_exact(&mut notes)
        .map_err(|_| damaged("the annotation field is cut short"))?;
    let spec = PcmSpec {
        sample_rate: rate,
        layout,
        format: encoding.format,
    };
    let frames = bytes / (encoding.stored_bytes as u64 * u64::from(channels));
    let info = StreamInfo {
        container: "AU",
        codec: encoding.codec,
        spec,
        total_frames: Some(frames),
        bit_depth: Some(encoding.bit_depth),
        bitrate_bps: u32::try_from(
            u64::from(rate) * u64::from(channels) * u64::from(encoding.bit_depth),
        )
        .ok(),
    };
    RawDecoder::new(info, annotation(&notes), file, offset, encoding.conversion)
}

pub struct AuEncoder {
    caps: EncoderCaps,
    encoding: AuEncoding,
    spec: Option<PcmSpec>,
    size_at: u64,
    data_bytes: u64,
    scratch: Vec<u8>,
}

impl AuEncoder {
    pub fn new(encoding: AuEncoding) -> Self {
        let (name, lossy, formats): (_, _, &'static [SampleFormat]) = match encoding {
            AuEncoding::Pcm => ("AU", false, &PCM_FORMATS),
            AuEncoding::MuLaw => ("G.711 µ-law", true, &[SampleFormat::S16]),
            AuEncoding::ALaw => ("G.711 A-law", true, &[SampleFormat::S16]),
        };
        Self {
            caps: EncoderCaps {
                codec: CodecInfo { name, lossy },
                sample_rates: SampleRates::ANY,
                max_channels: 32,
                formats,
                quality: QualitySupport::NONE,
                tags: TagContainer::Au,
            },
            encoding,
            spec: None,
            size_at: 0,
            data_bytes: 0,
            scratch: Vec::new(),
        }
    }

    fn code(&self, format: SampleFormat) -> u32 {
        match (self.encoding, format) {
            (AuEncoding::MuLaw, _) => MULAW,
            (AuEncoding::ALaw, _) => ALAW,
            (_, SampleFormat::U8) => 2,
            (_, SampleFormat::S16) => 3,
            (_, SampleFormat::S24) => 4,
            (_, SampleFormat::S32) => 5,
            (_, SampleFormat::F32) => 6,
            (_, SampleFormat::F64) => 7,
        }
    }
}

fn annotation_text(tags: &AudioTags) -> String {
    let mut lines = Vec::new();
    let mut push = |key: &str, value: Option<String>| {
        lines.extend(value.map(|value| format!("{key}={value}")));
    };
    push("TITLE", tags.title.clone());
    push("ARTIST", tags.artist.clone());
    push("ALBUM", tags.album.clone());
    push("GENRE", tags.genre.clone());
    push("DATE", tags.year.map(|year| year.to_string()));
    push("TRACKNUMBER", tags.track.as_ref().map(number_text));
    push("COMMENT", tags.comment.clone());
    lines.join("\n")
}

impl PcmEncoder for AuEncoder {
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
        if !self.caps.formats.contains(&spec.format) {
            return Err(unsupported(format!(
                "{} samples in this AU encoding",
                spec.format
            )));
        }
        let mut notes = annotation_text(tags).into_bytes();
        if !notes.is_empty() {
            notes.push(0);
            notes.extend(&[0_u8; 4][..notes.len().wrapping_neg() & 3]);
        }
        let offset = HEADER_BYTES as u32 + notes.len() as u32;
        let mut head = MAGIC.to_vec();
        head.extend(offset.to_be_bytes());
        head.extend(UNKNOWN_SIZE.to_be_bytes());
        head.extend(self.code(spec.format).to_be_bytes());
        head.extend(spec.sample_rate.to_be_bytes());
        head.extend(u32::from(spec.layout.channels()).to_be_bytes());
        head.extend(notes);
        let start = sink.stream_position()?;
        sink.write_all(&head)?;
        self.spec = Some(*spec);
        self.size_at = start + 8;
        self.data_bytes = 0;
        Ok(())
    }

    fn write(&mut self, sink: &mut dyn OutputSink, chunk: &PcmChunk) -> Result<(), CodecError> {
        let format = chunk.spec().format;
        self.scratch.clear();
        match self.encoding {
            AuEncoding::MuLaw | AuEncoding::ALaw => {
                let encode = if self.encoding == AuEncoding::MuLaw {
                    mulaw_encode
                } else {
                    alaw_encode
                };
                self.scratch.extend(
                    chunk
                        .bytes()
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|pair| encode(i16::from_le_bytes([pair[0], pair[1]]))),
                );
            }
            AuEncoding::Pcm => {
                self.scratch.extend(chunk.bytes());
                if format == SampleFormat::U8 {
                    self.scratch.iter_mut().for_each(|byte| *byte ^= 0x80);
                } else {
                    self.scratch
                        .chunks_exact_mut(format.bytes())
                        .for_each(<[u8]>::reverse);
                }
            }
        }
        if self.data_bytes + self.scratch.len() as u64 > MAX_DATA {
            return Err(unsupported(
                "AU holds at most 4 GiB; convert to WAV or FLAC instead",
            ));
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
        sink.write_all(&(self.data_bytes as u32).to_be_bytes())?;
        sink.seek(SeekFrom::End(0))?;
        Ok(())
    }

    fn working_set_bytes(&self) -> usize {
        self.scratch.capacity()
    }
}
