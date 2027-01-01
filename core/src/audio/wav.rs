use std::fs::File;
use std::io::{BufReader, Read, SeekFrom};
use std::path::Path;

use super::bytes::{damaged, read_chunk, read_small, text, unsupported, Bytes, Chunk, MAX_CHUNKS};
use super::error::CodecError;
use super::metadata::{AudioTags, TagContainer};
use super::mp3::id3::chunk_tags;
use super::options::{EncoderCaps, Quality, QualitySupport, SampleRates};
use super::pcm::{default_mask, ChannelLayout, PcmChunk, PcmSpec, SampleFormat, SIX_ONE_SIDE_MASK};
use super::pipeline::{OutputSink, PcmEncoder};
use super::raw::{Conversion, RawDecoder};
use super::stream::{CodecInfo, StreamInfo};
use super::tag_text::{number_of, number_text, year};

const EXTENSIBLE: u16 = 0xFFFE;
const UNSIZED: u64 = 0xFFFF_FFFF;
const SUBFORMAT_TAIL: [u8; 14] = [0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71];

struct Format {
    spec: PcmSpec,
    valid_bits: u16,
}

pub fn open_wav(path: &Path) -> Result<RawDecoder, CodecError> {
    let file = File::open(path)?;
    let len = file.metadata()?.len();
    let mut file = BufReader::new(file);
    let mut head = [0; 12];
    file.read_exact(&mut head)
        .map_err(|_| damaged("the file is too short to be a WAV file"))?;
    let rf64 = match &head[..4] {
        b"RIFF" => false,
        b"RF64" | b"BW64" => true,
        _ => return Err(damaged("the file does not start with a RIFF header")),
    };
    if &head[8..] != b"WAVE" {
        return Err(damaged("the RIFF file is not a WAVE file"));
    }

    let mut format = None;
    let mut data: Option<Chunk> = None;
    let mut ds64_data = None;
    let mut tags = AudioTags::default();
    let mut bext = None;
    let mut at = 12;
    let mut id3 = None;
    for _ in 0..MAX_CHUNKS {
        let Some(mut chunk) = read_chunk(&mut file, at, len, false)? else {
            break;
        };
        match &chunk.id {
            b"ds64" => {
                if let Some(body) = read_small(&mut file, &chunk, len)? {
                    let mut fields = Bytes::new(&body);
                    fields.u64_le()?;
                    ds64_data = Some(fields.u64_le()?);
                }
            }
            b"fmt " => {
                let body = read_small(&mut file, &chunk, len)?
                    .ok_or_else(|| damaged("the fmt chunk is cut short or oversized"))?;
                format = Some(parse_format(&body)?);
            }
            b"data" if data.is_none() => {
                chunk.size = match chunk.size {
                    UNSIZED if rf64 => ds64_data.ok_or_else(|| {
                        damaged("the RF64 file has no ds64 chunk before its data")
                    })?,
                    UNSIZED => len.saturating_sub(chunk.start),
                    size => size,
                };
                data = Some(chunk);
            }
            b"LIST" => {
                if let Some(body) = read_small(&mut file, &chunk, len)? {
                    info_tags(&body, &mut tags);
                }
            }
            b"id3 " | b"ID3 " if id3.is_none() => {
                id3 = Some((chunk.start, chunk.end().min(len)));
            }
            b"bext" => {
                if let Some(body) = read_small(&mut file, &chunk, len)? {
                    bext = text(&body[..body.len().min(256)]);
                }
            }
            _ => {}
        }
        at = chunk.next();
    }
    if let Some((start, end)) = id3 {
        tags.fill_from(chunk_tags(&mut file, start, end, path)?);
    }
    if tags.comment.is_none() {
        tags.comment = bext;
    }
    let format = format.ok_or_else(|| damaged("the file has no fmt chunk"))?;
    let data = data.ok_or_else(|| damaged("the file has no data chunk"))?;
    let available = len.saturating_sub(data.start);
    if data.size > available {
        return Err(damaged(format!(
            "the data chunk declares {} bytes but the file holds only {available} after its header",
            data.size
        )));
    }
    let frame_bytes = format.spec.frame_bytes() as u64;
    if data.size % frame_bytes != 0 {
        return Err(damaged(
            "the data chunk ends in the middle of a sample frame",
        ));
    }
    let info = StreamInfo {
        container: "WAV",
        codec: CodecInfo {
            name: "PCM",
            lossy: false,
        },
        spec: format.spec,
        total_frames: Some(data.size / frame_bytes),
        bit_depth: Some(format.valid_bits),
        bitrate_bps: pcm_bitrate(&format.spec),
    };
    RawDecoder::new(info, tags, file, data.start, Conversion::Native)
}

pub(super) fn pcm_bitrate(spec: &PcmSpec) -> Option<u32> {
    let bits = u64::from(spec.sample_rate) * spec.frame_bytes() as u64 * 8;
    u32::try_from(bits).ok()
}

fn parse_format(body: &[u8]) -> Result<Format, CodecError> {
    let mut fields = Bytes::new(body);
    let tag = fields.u16_le()?;
    let channels = fields.u16_le()?;
    let rate = fields.u32_le()?;
    fields.u32_le()?;
    let align = usize::from(fields.u16_le()?);
    let bits = fields.u16_le()?;
    let (tag, valid_bits, mask) = if tag == EXTENSIBLE && fields.left() >= 24 {
        fields.u16_le()?;
        let valid = fields.u16_le()?;
        let mask = fields.u32_le()?;
        let sub = fields.array::<16>()?;
        (u16::from_le_bytes([sub[0], sub[1]]), valid, mask)
    } else {
        (tag, bits, 0)
    };
    let layout = ChannelLayout::with_mask(channels, mask)
        .ok_or_else(|| damaged("the file declares no channels"))?;
    let bytes = align / usize::from(channels);
    if bytes == 0 || bytes * usize::from(channels) != align {
        return Err(damaged(
            "the block alignment does not fit the channel count",
        ));
    }
    if usize::from(bits) > bytes * 8 || valid_bits > bits || valid_bits == 0 {
        return Err(damaged("the bit depth does not fit the sample size"));
    }
    let format = match (tag, bytes) {
        (1, 1) => SampleFormat::U8,
        (1, 2) => SampleFormat::S16,
        (1, 3) => SampleFormat::S24,
        (1, 4) => SampleFormat::S32,
        (3, 4) => SampleFormat::F32,
        (3, 8) => SampleFormat::F64,
        (1 | 3, bytes) => return Err(unsupported(format!("{}-bit samples", bytes * 8))),
        (tag, _) => {
            return Err(unsupported(format!(
                "WAV format {tag:#06x}; only uncompressed PCM and float WAV files convert"
            )))
        }
    };
    Ok(Format {
        spec: PcmSpec {
            sample_rate: rate,
            layout,
            format,
        },
        valid_bits,
    })
}

fn info_tags(body: &[u8], tags: &mut AudioTags) {
    if body.get(..4) != Some(b"INFO") {
        return;
    }
    let mut at = 4_usize;
    while at + 8 <= body.len() {
        let id = &body[at..at + 4];
        let size =
            u32::from_le_bytes([body[at + 4], body[at + 5], body[at + 6], body[at + 7]]) as usize;
        let start = at + 8;
        let end = start.saturating_add(size).min(body.len());
        at = end.saturating_add(size & 1);
        let Some(value) = text(&body[start..end]) else {
            continue;
        };
        match id {
            b"INAM" => tags.title = Some(value),
            b"IART" => tags.artist = Some(value),
            b"IPRD" => tags.album = Some(value),
            b"ITRK" | b"IPRT" => tags.track = tags.track.or_else(|| number_of(&value)),
            b"ICRD" => tags.year = year(&value),
            b"IGNR" => tags.genre = Some(value),
            b"ICMT" => tags.comment = Some(value),
            _ => {}
        }
    }
}

pub struct WavEncoder {
    caps: EncoderCaps,
    spec: Option<PcmSpec>,
    data_start: u64,
    data_bytes: u64,
}

impl Default for WavEncoder {
    fn default() -> Self {
        Self {
            caps: EncoderCaps {
                codec: CodecInfo {
                    name: "WAV",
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
                tags: TagContainer::Riff,
            },
            spec: None,
            data_start: 0,
            data_bytes: 0,
        }
    }
}

fn push_chunk(out: &mut Vec<u8>, id: &[u8; 4], body: &[u8]) {
    out.extend(id);
    out.extend((body.len() as u32).to_le_bytes());
    out.extend(body);
    if body.len() % 2 == 1 {
        out.push(0);
    }
}

fn channel_mask(layout: ChannelLayout) -> u32 {
    if layout.is_six_one_side() {
        return SIX_ONE_SIDE_MASK;
    }
    layout
        .named_mask()
        .unwrap_or_else(|| default_mask(layout.channels()))
}

fn fmt_body(spec: &PcmSpec) -> Vec<u8> {
    let channels = spec.layout.channels();
    let bytes = spec.format.bytes() as u16;
    let align = channels * bytes;
    let tag: u16 = if matches!(spec.format, SampleFormat::F32 | SampleFormat::F64) {
        3
    } else {
        1
    };
    let extensible = channels > 2 || spec.layout.named_mask().is_some();
    let mut body = Vec::new();
    body.extend(if extensible { EXTENSIBLE } else { tag }.to_le_bytes());
    body.extend(channels.to_le_bytes());
    body.extend(spec.sample_rate.to_le_bytes());
    body.extend((spec.sample_rate * u32::from(align)).to_le_bytes());
    body.extend(align.to_le_bytes());
    body.extend((bytes * 8).to_le_bytes());
    if extensible {
        body.extend(22_u16.to_le_bytes());
        body.extend((bytes * 8).to_le_bytes());
        body.extend(channel_mask(spec.layout).to_le_bytes());
        body.extend(tag.to_le_bytes());
        body.extend(SUBFORMAT_TAIL);
    }
    body
}

fn info_body(tags: &AudioTags) -> Option<Vec<u8>> {
    let track = tags.track.as_ref().map(number_text);
    let year = tags.year.map(|year| year.to_string());
    let fields: [(&[u8; 4], Option<&String>); 7] = [
        (b"INAM", tags.title.as_ref()),
        (b"IART", tags.artist.as_ref()),
        (b"IPRD", tags.album.as_ref()),
        (b"ITRK", track.as_ref()),
        (b"ICRD", year.as_ref()),
        (b"IGNR", tags.genre.as_ref()),
        (b"ICMT", tags.comment.as_ref()),
    ];
    let mut body = b"INFO".to_vec();
    let mut any = false;
    for (id, value) in fields {
        if let Some(value) = value {
            let mut text = value.as_bytes().to_vec();
            text.push(0);
            push_chunk(&mut body, id, &text);
            any = true;
        }
    }
    any.then_some(body)
}

impl PcmEncoder for WavEncoder {
    fn caps(&self) -> &EncoderCaps {
        &self.caps
    }

    fn held_layout(&self, wanted: ChannelLayout) -> ChannelLayout {
        wanted
    }

    fn holds_speakers(&self, _layout: ChannelLayout) -> bool {
        true
    }

    fn begin(
        &mut self,
        sink: &mut dyn OutputSink,
        spec: &PcmSpec,
        _quality: Option<Quality>,
        tags: &AudioTags,
    ) -> Result<(), CodecError> {
        let mut head = b"RIFF\0\0\0\0WAVE".to_vec();
        push_chunk(&mut head, b"JUNK", &[0; 28]);
        push_chunk(&mut head, b"fmt ", &fmt_body(spec));
        if let Some(info) = info_body(tags) {
            push_chunk(&mut head, b"LIST", &info);
        }
        head.extend(b"data\0\0\0\0");
        let start = sink.stream_position()?;
        sink.write_all(&head)?;
        self.spec = Some(*spec);
        self.data_start = start + head.len() as u64;
        self.data_bytes = 0;
        Ok(())
    }

    fn write(&mut self, sink: &mut dyn OutputSink, chunk: &PcmChunk) -> Result<(), CodecError> {
        sink.write_all(chunk.bytes())?;
        self.data_bytes += chunk.bytes().len() as u64;
        Ok(())
    }

    fn finish(&mut self, sink: &mut dyn OutputSink) -> Result<(), CodecError> {
        let spec = self
            .spec
            .ok_or_else(|| damaged("the encoder was not started"))?;
        let pad = self.data_bytes & 1;
        if pad == 1 {
            sink.write_all(&[0])?;
        }
        let riff = self.data_start + self.data_bytes + pad - 8;
        let size_at = self.data_start - 4;
        if riff >= UNSIZED || self.data_bytes >= UNSIZED {
            let frames = self.data_bytes / spec.frame_bytes() as u64;
            sink.seek(SeekFrom::Start(0))?;
            sink.write_all(b"RF64")?;
            sink.write_all(&(UNSIZED as u32).to_le_bytes())?;
            sink.seek(SeekFrom::Start(12))?;
            sink.write_all(b"ds64")?;
            sink.write_all(&28_u32.to_le_bytes())?;
            sink.write_all(&riff.to_le_bytes())?;
            sink.write_all(&self.data_bytes.to_le_bytes())?;
            sink.write_all(&frames.to_le_bytes())?;
            sink.write_all(&0_u32.to_le_bytes())?;
            sink.seek(SeekFrom::Start(size_at))?;
            sink.write_all(&(UNSIZED as u32).to_le_bytes())?;
        } else {
            sink.seek(SeekFrom::Start(4))?;
            sink.write_all(&(riff as u32).to_le_bytes())?;
            sink.seek(SeekFrom::Start(size_at))?;
            sink.write_all(&(self.data_bytes as u32).to_le_bytes())?;
        }
        sink.seek(SeekFrom::End(0))?;
        Ok(())
    }

    fn working_set_bytes(&self) -> usize {
        0
    }
}
