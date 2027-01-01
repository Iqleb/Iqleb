use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use super::bytes::{
    channel_bitmap, damaged, read_chunk, read_small, text, unsupported, Bytes, MAX_CHUNKS,
};
use super::error::CodecError;
use super::metadata::{AudioTags, TagContainer};
use super::mp3::id3::chunk_tags;
use super::options::{EncoderCaps, Quality, QualitySupport, SampleRates};
use super::pcm::{ChannelLayout, PcmChunk, PcmSpec, SampleFormat};
use super::pipeline::{OutputSink, PcmEncoder};
use super::raw::{Conversion, RawDecoder};
use super::stream::{CodecInfo, StreamInfo};
use super::wav::pcm_bitrate;

const MAX_FORM: u64 = u32::MAX as u64;

struct Comm {
    spec: PcmSpec,
    frames: u32,
    bits: u16,
    conversion: Conversion,
}

fn extended_rate(bytes: [u8; 10]) -> Result<u32, CodecError> {
    let exponent = u16::from_be_bytes([bytes[0], bytes[1]]);
    let mantissa = u64::from_be_bytes(bytes[2..].try_into().expect("eight bytes"));
    if exponent & 0x8000 != 0 {
        return Err(damaged("the sample rate is negative"));
    }
    if mantissa == 0 {
        return Ok(0);
    }
    let top = i32::from(exponent) - 16383;
    if top < 0 {
        return Ok(0);
    }
    if top > 40 {
        return Ok(u32::MAX);
    }
    let shift = 63 - top;
    if shift > 0 && mantissa << (64 - shift) != 0 {
        return Err(unsupported("a sample rate that is not a whole number"));
    }
    Ok(u32::try_from(mantissa >> shift).unwrap_or(u32::MAX))
}

fn rate_extended(rate: u32) -> [u8; 10] {
    let zeros = rate.leading_zeros();
    let exponent = 16383 + (31 - zeros as u16);
    let mantissa = u64::from(rate) << (32 + zeros);
    let mut out = [0; 10];
    out[..2].copy_from_slice(&exponent.to_be_bytes());
    out[2..].copy_from_slice(&mantissa.to_be_bytes());
    out
}

fn parse_comm(body: &[u8], aifc: bool) -> Result<Comm, CodecError> {
    let mut fields = Bytes::new(body);
    let channels = fields.u16_be()?;
    let frames = fields.u32_be()?;
    let bits = fields.u16_be()?;
    let rate = extended_rate(fields.array()?)?;
    let kind = if aifc { fields.array::<4>()? } else { *b"NONE" };
    let layout =
        ChannelLayout::new(channels).ok_or_else(|| damaged("the file declares no channels"))?;
    if bits == 0 {
        return Err(damaged("the file declares a bit depth of zero"));
    }
    let bytes = usize::from(bits).div_ceil(8);
    let (format, conversion) = match (&kind, bytes) {
        (b"NONE" | b"twos" | b"in24" | b"in32", 1) => (SampleFormat::U8, Conversion::FlipSign),
        (b"NONE" | b"twos" | b"in24" | b"in32", 2) => (SampleFormat::S16, Conversion::SwapBytes),
        (b"NONE" | b"twos" | b"in24" | b"in32", 3) => (SampleFormat::S24, Conversion::SwapBytes),
        (b"NONE" | b"twos" | b"in24" | b"in32", 4) => (SampleFormat::S32, Conversion::SwapBytes),
        (b"sowt", 1) => (SampleFormat::U8, Conversion::FlipSign),
        (b"sowt", 2) => (SampleFormat::S16, Conversion::Native),
        (b"sowt", 3) => (SampleFormat::S24, Conversion::Native),
        (b"sowt", 4) => (SampleFormat::S32, Conversion::Native),
        (b"raw ", 1) => (SampleFormat::U8, Conversion::Native),
        (b"fl32" | b"FL32", 4) => (SampleFormat::F32, Conversion::SwapBytes),
        (b"fl64" | b"FL64", 8) => (SampleFormat::F64, Conversion::SwapBytes),
        (
            b"NONE" | b"twos" | b"in24" | b"in32" | b"sowt" | b"raw " | b"fl32" | b"FL32" | b"fl64"
            | b"FL64",
            _,
        ) => return Err(unsupported(format!("{bits}-bit samples"))),
        (other, _) => {
            return Err(unsupported(format!(
                "AIFF-C compression '{}'; only uncompressed AIFF and AIFF-C files convert",
                String::from_utf8_lossy(other)
            )))
        }
    };
    Ok(Comm {
        spec: PcmSpec {
            sample_rate: rate,
            layout,
            format,
        },
        frames,
        bits,
        conversion,
    })
}

pub fn open_aiff(path: &Path) -> Result<RawDecoder, CodecError> {
    let file = File::open(path)?;
    let len = file.metadata()?.len();
    let mut file = BufReader::new(file);
    let mut head = [0; 12];
    file.read_exact(&mut head)
        .map_err(|_| damaged("the file is too short to be an AIFF file"))?;
    if &head[..4] != b"FORM" {
        return Err(damaged("the file does not start with a FORM header"));
    }
    let aifc = match &head[8..] {
        b"AIFF" => false,
        b"AIFC" => true,
        _ => return Err(damaged("the FORM file is not an AIFF file")),
    };

    let mut comm = None;
    let mut mask = None;
    let mut sound = None;
    let mut tags = AudioTags::default();
    let mut at = 12;
    let mut id3 = None;
    for _ in 0..MAX_CHUNKS {
        let Some(chunk) = read_chunk(&mut file, at, len, true)? else {
            break;
        };
        match &chunk.id {
            b"COMM" => {
                let body = read_small(&mut file, &chunk, len)?
                    .ok_or_else(|| damaged("the COMM chunk is cut short or oversized"))?;
                comm = Some(parse_comm(&body, aifc)?);
            }
            b"CHAN" => {
                mask = read_small(&mut file, &chunk, len)?.and_then(|body| channel_bitmap(&body));
            }
            b"SSND" if sound.is_none() => {
                sound = Some(chunk);
            }
            b"NAME" | b"AUTH" | b"ANNO" => {
                if let Some(value) =
                    read_small(&mut file, &chunk, len)?.and_then(|body| text(&body))
                {
                    match &chunk.id {
                        b"NAME" => tags.title = Some(value),
                        b"AUTH" => tags.artist = Some(value),
                        _ => {
                            tags.comment.get_or_insert(value);
                        }
                    }
                }
            }
            b"ID3 " if id3.is_none() => {
                id3 = Some((chunk.start, chunk.end().min(len)));
            }
            _ => {}
        }
        at = chunk.next();
    }
    let mut comm: Comm = comm.ok_or_else(|| damaged("the file has no COMM chunk"))?;
    if let Some(layout) = ChannelLayout::with_mask(comm.spec.layout.channels(), mask.unwrap_or(0)) {
        comm.spec.layout = layout;
    }
    let sound = sound.ok_or_else(|| damaged("the file has no SSND chunk"))?;
    if sound.size < 8 {
        return Err(damaged("the SSND chunk is shorter than its header"));
    }
    let mut offsets = [0; 8];
    file.seek(SeekFrom::Start(sound.start))?;
    file.read_exact(&mut offsets)
        .map_err(|_| damaged("the SSND chunk is cut short"))?;
    let skip = u64::from(u32::from_be_bytes(
        offsets[..4].try_into().expect("four bytes"),
    ));
    let data_start = sound.start + 8 + skip;
    let needed = u64::from(comm.frames) * comm.spec.frame_bytes() as u64;
    if data_start + needed > sound.end() {
        return Err(damaged(
            "the COMM chunk declares more sample frames than the SSND chunk holds",
        ));
    }
    if data_start + needed > len {
        return Err(damaged(format!(
            "the sound data declares {needed} bytes but the file ends before them"
        )));
    }
    if let Some((start, end)) = id3 {
        tags.fill_from(chunk_tags(&mut file, start, end, path)?);
    }
    let info = StreamInfo {
        container: "AIFF",
        codec: CodecInfo {
            name: "PCM",
            lossy: false,
        },
        spec: comm.spec,
        total_frames: Some(u64::from(comm.frames)),
        bit_depth: Some(comm.bits),
        bitrate_bps: pcm_bitrate(&comm.spec),
    };
    RawDecoder::new(info, tags, file, data_start, comm.conversion)
}

pub struct AiffEncoder {
    caps: EncoderCaps,
    spec: Option<PcmSpec>,
    frames_at: u64,
    size_at: u64,
    data_start: u64,
    data_bytes: u64,
    scratch: Vec<u8>,
}

impl Default for AiffEncoder {
    fn default() -> Self {
        Self {
            caps: EncoderCaps {
                codec: CodecInfo {
                    name: "AIFF",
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
                tags: TagContainer::Aiff,
            },
            spec: None,
            frames_at: 0,
            size_at: 0,
            data_start: 0,
            data_bytes: 0,
            scratch: Vec::new(),
        }
    }
}

fn push_chunk(out: &mut Vec<u8>, id: &[u8; 4], body: &[u8]) {
    out.extend(id);
    out.extend((body.len() as u32).to_be_bytes());
    out.extend(body);
    if body.len() % 2 == 1 {
        out.push(0);
    }
}

impl PcmEncoder for AiffEncoder {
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
        let float = match spec.format {
            SampleFormat::F32 => Some((b"fl32", &b"32-bit floating point"[..])),
            SampleFormat::F64 => Some((b"fl64", &b"64-bit floating point"[..])),
            _ => None,
        };
        let aifc = float.is_some();
        let mut head = b"FORM\0\0\0\0".to_vec();
        head.extend(if aifc { b"AIFC" } else { b"AIFF" });
        if aifc {
            push_chunk(&mut head, b"FVER", &0xA280_5140_u32.to_be_bytes());
        }
        let comm_at = head.len() as u64;
        let mut comm = Vec::new();
        comm.extend(spec.layout.channels().to_be_bytes());
        comm.extend(0_u32.to_be_bytes());
        comm.extend(spec.format.bits().to_be_bytes());
        comm.extend(rate_extended(spec.sample_rate));
        if let Some((kind, name)) = float {
            comm.extend(kind);
            comm.push(name.len() as u8);
            comm.extend(name);
            if comm.len() % 2 == 1 {
                comm.push(0);
            }
        }
        push_chunk(&mut head, b"COMM", &comm);
        let texts: [(&[u8; 4], &Option<String>); 3] = [
            (b"NAME", &tags.title),
            (b"AUTH", &tags.artist),
            (b"ANNO", &tags.comment),
        ];
        for (id, value) in texts {
            if let Some(value) = value {
                push_chunk(&mut head, id, value.as_bytes());
            }
        }
        let sound_at = head.len() as u64;
        head.extend(b"SSND\0\0\0\0");
        head.extend([0; 8]);
        let start = sink.stream_position()?;
        sink.write_all(&head)?;
        self.spec = Some(*spec);
        self.frames_at = start + comm_at + 8 + 2;
        self.size_at = start + sound_at + 4;
        self.data_start = start + head.len() as u64;
        self.data_bytes = 0;
        Ok(())
    }

    fn write(&mut self, sink: &mut dyn OutputSink, chunk: &PcmChunk) -> Result<(), CodecError> {
        let spec = chunk.spec();
        if self.data_start + self.data_bytes + chunk.bytes().len() as u64 + 1 > MAX_FORM + 8 {
            return Err(unsupported(
                "AIFF holds at most 4 GiB; convert to WAV or FLAC instead",
            ));
        }
        self.scratch.clear();
        self.scratch.extend(chunk.bytes());
        if spec.format == SampleFormat::U8 {
            self.scratch.iter_mut().for_each(|byte| *byte ^= 0x80);
        } else {
            self.scratch
                .chunks_exact_mut(spec.format.bytes())
                .for_each(<[u8]>::reverse);
        }
        sink.write_all(&self.scratch)?;
        self.data_bytes += self.scratch.len() as u64;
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
        let form = self.data_start + self.data_bytes + pad - 8;
        let frames = self.data_bytes / spec.frame_bytes() as u64;
        if form > MAX_FORM || frames > MAX_FORM {
            return Err(unsupported(
                "AIFF holds at most 4 GiB; convert to WAV or FLAC instead",
            ));
        }
        sink.seek(SeekFrom::Start(4))?;
        sink.write_all(&(form as u32).to_be_bytes())?;
        sink.seek(SeekFrom::Start(self.frames_at))?;
        sink.write_all(&(frames as u32).to_be_bytes())?;
        sink.seek(SeekFrom::Start(self.size_at))?;
        sink.write_all(&((self.data_bytes + 8) as u32).to_be_bytes())?;
        sink.seek(SeekFrom::End(0))?;
        Ok(())
    }

    fn working_set_bytes(&self) -> usize {
        self.scratch.capacity()
    }
}
