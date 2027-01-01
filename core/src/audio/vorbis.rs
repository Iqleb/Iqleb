use std::fs::File;
use std::io::BufReader;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;

use symphonia_codec_vorbis::VorbisDecoder;
use symphonia_core::codecs::audio::well_known::CODEC_ID_VORBIS;
use symphonia_core::codecs::audio::{AudioCodecParameters, AudioDecoder, AudioDecoderOptions};
use symphonia_core::packet::PacketRef;
use symphonia_core::units::{Duration, Timestamp};

use super::bytes::{damaged, unsupported, Bytes};
use super::error::CodecError;
use super::flac::{picture, vorbis_tags};
use super::limits::{MAX_ART_BYTES, MAX_TAG_BYTES};
use super::metadata::{AudioTags, CoverArt};
use super::ogg::{last_granule, read_page, PacketReader, PagePackets, CHAINED};
use super::pcm::{ChannelLayout, PcmChunk, PcmSpec, SampleFormat};
use super::pipeline::PcmDecoder;
use super::stream::{CodecInfo, StreamInfo};

mod packet_work;

const MAX_HEADER_PACKET: usize = MAX_ART_BYTES / 3 * 4 + MAX_TAG_BYTES + (1 << 16);
const MAX_AUDIO_PACKET: usize = 1 << 20;
const MAX_CODEBOOK_ENTRIES: u64 = 128 * 1024;
const MAX_CODEWORD_BITS: usize = 32;
const BLOCK_BITS: usize = 8;
const TABLE_ENTRY_BYTES: u64 = 8;
const BLOCK_WORK_BYTES: u64 = 320;
const ENTRY_WORK_BYTES: u64 = 32;
const VALUE_WORK_BYTES: u64 = 4;
const MAX_DECODED_CHANNELS: u16 = 2;
const FRONT_COVER: u32 = 3;
const IDENT_BYTES: usize = 30;
const SAMPLE_BYTES: usize = 4;

struct Ident {
    channels: u8,
    rate: u32,
    nominal_bitrate: i32,
    long_block: usize,
}

fn identify(packet: &[u8]) -> Result<(), CodecError> {
    let named = |codec: &str| {
        Err(unsupported(format!(
            "the Ogg stream carries {codec}, which Iqleb does not convert; it reads Ogg files that hold Vorbis audio"
        )))
    };
    match packet {
        [0x01, b'v', b'o', b'r', b'b', b'i', b's', ..] => Ok(()),
        [b'O', b'p', b'u', b's', b'H', b'e', b'a', b'd', ..] => named("Opus audio"),
        [0x7F, b'F', b'L', b'A', b'C', ..] => named("FLAC audio"),
        [b'S', b'p', b'e', b'e', b'x', ..] => named("Speex audio"),
        [0x80, b't', b'h', b'e', b'o', b'r', b'a', ..] => named("Theora video"),
        _ => named("a codec Iqleb does not recognise"),
    }
}

fn ident(packet: &[u8]) -> Result<Ident, CodecError> {
    let invalid = || damaged("the Vorbis identification header holds impossible values");
    let mut fields = Bytes::new(packet);
    fields.take(7)?;
    if fields.u32_le()? != 0 {
        return Err(damaged(
            "the Vorbis identification header names an unknown version",
        ));
    }
    let channels = fields.take(1)?[0];
    let rate = fields.u32_le()?;
    fields.take(4)?;
    let nominal_bitrate = i32::from_le_bytes(fields.array()?);
    fields.take(4)?;
    let blocks = fields.take(1)?[0];
    let framing = fields.take(1)?[0];
    let (short, long) = (blocks & 0x0F, blocks >> 4);
    if channels == 0 || rate == 0 || framing & 1 == 0 || !(6..=13).contains(&short) {
        return Err(invalid());
    }
    if !(short..=13).contains(&long) {
        return Err(invalid());
    }
    Ok(Ident {
        channels,
        rate,
        nominal_bitrate,
        long_block: 1 << long,
    })
}

fn base64(text: &[u8]) -> Option<Vec<u8>> {
    let value = |byte: u8| match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let text = text
        .strip_suffix(b"==")
        .or_else(|| text.strip_suffix(b"="))
        .unwrap_or(text);
    let mut out = Vec::with_capacity((text.len() / 4 * 3 + 2).min(MAX_HEADER_PACKET));
    let mut buffer = 0_u32;
    let mut bits = 0;
    for byte in text {
        buffer = (buffer << 6) | u32::from(value(*byte)?);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    Some(out)
}

fn cover(body: &[u8]) -> Option<CoverArt> {
    let mut fields = Bytes::new(body);
    let vendor = fields.u32_le().ok()? as usize;
    fields.take(vendor).ok()?;
    let mut chosen: Option<(u32, CoverArt)> = None;
    for _ in 0..fields.u32_le().ok()? {
        let length = fields.u32_le().ok()? as usize;
        let entry = fields.take(length).ok()?;
        let Some(split) = entry.iter().position(|byte| *byte == b'=') else {
            continue;
        };
        if !entry[..split].eq_ignore_ascii_case(b"METADATA_BLOCK_PICTURE") {
            continue;
        }
        let Some((kind, art)) = base64(&entry[split + 1..]).and_then(|block| picture(&block).ok())
        else {
            continue;
        };
        if chosen
            .as_ref()
            .is_none_or(|(held, _)| *held != FRONT_COVER && kind == FRONT_COVER)
        {
            chosen = Some((kind, art));
        }
    }
    chosen.map(|(_, art)| art)
}

fn comment(packet: &[u8]) -> Result<AudioTags, CodecError> {
    let body = packet
        .strip_prefix(b"\x03vorbis")
        .ok_or_else(|| damaged("the second Vorbis header is not a comment header"))?;
    let mut tags = AudioTags::default();
    let _ = vorbis_tags(body, &mut tags);
    tags.cover = cover(body);
    Ok(tags)
}

struct Bits<'a> {
    data: &'a [u8],
    at: u64,
}

impl Bits<'_> {
    fn ended() -> CodecError {
        damaged("the Vorbis setup header ends inside a codebook")
    }

    fn skip(&mut self, count: u64) -> Result<(), CodecError> {
        let at = self.at.checked_add(count).ok_or_else(Self::ended)?;
        if at > self.data.len() as u64 * 8 {
            return Err(Self::ended());
        }
        self.at = at;
        Ok(())
    }

    fn read(&mut self, count: u32) -> Result<u64, CodecError> {
        let start = self.at;
        self.skip(u64::from(count))?;
        Ok((0..u64::from(count)).fold(0, |value, bit| {
            let at = start + bit;
            let set = self.data[(at / 8) as usize] >> (at % 8) & 1;
            value | u64::from(set) << bit
        }))
    }
}

fn ilog(value: u64) -> u32 {
    u64::BITS - value.leading_zeros()
}

fn lookup1_values(entries: u64, dimensions: u64) -> u64 {
    let Ok(dimensions) = u32::try_from(dimensions) else {
        return u64::from(entries > 0);
    };
    if dimensions == 0 {
        return 0;
    }
    let mut root = (entries as f64).powf(1.0 / f64::from(dimensions)) as u64;
    while root
        .checked_pow(dimensions)
        .is_none_or(|power| power > entries)
    {
        root -= 1;
    }
    while (root + 1)
        .checked_pow(dimensions)
        .is_some_and(|power| power <= entries)
    {
        root += 1;
    }
    root
}

type CodewordLengths = [u64; MAX_CODEWORD_BITS + 1];

fn table_blocks(lengths: &CodewordLengths) -> u64 {
    let mut blocks = 1;
    for depth in (BLOCK_BITS..MAX_CODEWORD_BITS).step_by(BLOCK_BITS) {
        let (ended, longer) = lengths.split_at(depth + 1);
        let covered: u64 = ended
            .iter()
            .enumerate()
            .map(|(length, count)| count << (depth - length))
            .sum();
        blocks += (1_u64 << depth)
            .saturating_sub(covered)
            .min(longer.iter().sum());
    }
    blocks
}

fn codebook_bytes(setup: &[u8]) -> Result<(usize, Bits<'_>), CodecError> {
    let body = setup
        .strip_prefix(b"\x05vorbis")
        .ok_or_else(|| damaged("the third Vorbis header is not a setup header"))?;
    let mut bits = Bits { data: body, at: 0 };
    let mut held = 0_u64;
    let mut largest_work = 0_u64;
    for _ in 0..=bits.read(8)? {
        if bits.read(24)? != 0x56_4342 {
            return Err(damaged(
                "a Vorbis codebook does not start with its sync pattern",
            ));
        }
        let dimensions = bits.read(16)?;
        let entries = bits.read(24)?;
        if entries > MAX_CODEBOOK_ENTRIES {
            return Err(damaged(format!(
                "a Vorbis codebook declares {entries} entries, above the {MAX_CODEBOOK_ENTRIES} Iqleb decodes"
            )));
        }
        let mut lengths = [0; MAX_CODEWORD_BITS + 1];
        if bits.read(1)? == 0 {
            let sparse = bits.read(1)? == 1;
            for _ in 0..entries {
                if !sparse || bits.read(1)? == 1 {
                    lengths[bits.read(5)? as usize + 1] += 1;
                }
            }
        } else {
            let mut length = bits.read(5)? + 1;
            let mut entry = 0;
            while entry < entries {
                if length > 32 {
                    return Err(damaged(
                        "a Vorbis codebook declares a codeword longer than 32 bits",
                    ));
                }
                let count = bits.read(ilog(entries - entry))?;
                lengths[length as usize] = count;
                entry += count;
                length += 1;
            }
            if entry > entries {
                return Err(damaged(
                    "a Vorbis codebook declares more codewords than entries",
                ));
            }
        }
        let (values, vector) = match bits.read(4)? {
            0 => (0, 0),
            lookup @ (1 | 2) => {
                bits.skip(64)?;
                let width = bits.read(4)? + 1;
                bits.skip(1)?;
                let values = if lookup == 1 {
                    lookup1_values(entries, dimensions)
                } else {
                    entries * dimensions
                };
                bits.skip(values.saturating_mul(width))?;
                (values, entries * dimensions * SAMPLE_BYTES as u64)
            }
            _ => return Err(damaged("a Vorbis codebook uses a reserved lookup type")),
        };
        let blocks = table_blocks(&lengths);
        let longest = lengths.iter().rposition(|count| *count > 0).unwrap_or(0);
        let table = blocks.next_power_of_two()
            * (TABLE_ENTRY_BYTES << longest.clamp(BLOCK_BITS / 2, BLOCK_BITS));
        let work = table / 2
            + blocks * BLOCK_WORK_BYTES
            + entries * ENTRY_WORK_BYTES
            + values * VALUE_WORK_BYTES;
        held = held.saturating_add(table + vector);
        largest_work = largest_work.max(work);
    }
    let bytes = usize::try_from(held.saturating_add(largest_work)).unwrap_or(usize::MAX);
    Ok((bytes, bits))
}

pub struct OggVorbisDecoder {
    info: StreamInfo,
    tags: AudioTags,
    reader: PacketReader,
    headers: Box<[u8]>,
    codec: Option<VorbisDecoder>,
    queued: Option<PagePackets>,
    tables: usize,
    position: Option<u64>,
    pending: Vec<u8>,
    taken: usize,
    scratch: Vec<f32>,
    finished: bool,
    end_missing: bool,
    heavy_packets: bool,
}

pub fn open_ogg_vorbis(path: &Path) -> Result<OggVorbisDecoder, CodecError> {
    let file = File::open(path)?;
    let len = file.metadata()?.len();
    let mut file = BufReader::new(file);
    let first = read_page(&mut file)?
        .filter(|page| page.first())
        .ok_or_else(|| damaged("the file does not start with the first page of an Ogg stream"))?;
    let end = last_granule(&mut file, len, first.serial)?;
    let mut reader = PacketReader::new(file, &first, MAX_HEADER_PACKET);
    let mut page = Some(first);
    let mut headers = Vec::new();
    let mut queued = None;
    while headers.len() < 3 {
        let packets = reader
            .next_page(page.take())?
            .ok_or_else(|| damaged("the file ends before its Vorbis headers"))?;
        if let Some(first) = packets.packets.first().filter(|_| headers.is_empty()) {
            identify(first)?;
        }
        let mut rest = packets.packets.into_iter();
        headers.extend(rest.by_ref().take(3 - headers.len()));
        if headers.len() == 3 {
            let audio: Vec<_> = rest.collect();
            queued = Some(PagePackets {
                granule: packets.granule.filter(|_| !audio.is_empty()),
                packets: audio,
                last: packets.last,
            });
        } else if packets.last {
            return Err(damaged("the stream ends before its Vorbis headers"));
        }
    }
    reader.set_max_packet(MAX_AUDIO_PACKET);
    let ident = ident(&headers[0])?;
    let tags = comment(&headers[1])?;
    let (tables, rest) = codebook_bytes(&headers[2])?;
    let heavy_packets = packet_work::exceeds(rest, ident.channels, ident.long_block);
    let total_frames = end.filter(|frames| *frames > 0);
    let spec = PcmSpec {
        sample_rate: ident.rate,
        layout: ChannelLayout::new(u16::from(ident.channels)).expect("at least one channel"),
        format: SampleFormat::F32,
    };
    let bitrate_bps = u32::try_from(ident.nominal_bitrate)
        .ok()
        .filter(|bitrate| *bitrate > 0)
        .or_else(|| {
            total_frames
                .map(|total| u128::from(len) * 8 * u128::from(ident.rate) / u128::from(total))
                .and_then(|bits| u32::try_from(bits).ok())
        });
    let info = StreamInfo {
        container: "Ogg",
        codec: CodecInfo {
            name: "Vorbis",
            lossy: true,
        },
        spec,
        total_frames,
        bit_depth: None,
        bitrate_bps,
    };
    let channel_bytes = ident.long_block * SAMPLE_BYTES * 6;
    Ok(OggVorbisDecoder {
        info,
        tags,
        reader,
        headers: [&headers[0][..IDENT_BYTES], &headers[2][..]]
            .concat()
            .into_boxed_slice(),
        codec: None,
        queued,
        tables: tables.saturating_add(usize::from(ident.channels) * channel_bytes),
        position: None,
        pending: Vec::new(),
        taken: 0,
        scratch: Vec::new(),
        finished: false,
        end_missing: false,
        heavy_packets,
    })
}

impl OggVorbisDecoder {
    fn start(&mut self) -> Result<(), CodecError> {
        let channels = self.info.spec.layout.channels();
        if channels > MAX_DECODED_CHANNELS {
            return Err(unsupported(format!(
                "the Vorbis stream has {channels} channels; Iqleb decodes mono and stereo Vorbis only"
            )));
        }
        if self.heavy_packets {
            return Err(unsupported(
                "the Vorbis stream asks for more decoding work in each packet than Iqleb supports",
            ));
        }
        let mut params = AudioCodecParameters::new();
        params
            .for_codec(CODEC_ID_VORBIS)
            .with_extra_data(std::mem::take(&mut self.headers));
        let built = catch_unwind(AssertUnwindSafe(|| {
            VorbisDecoder::try_new(&params, &AudioDecoderOptions::default())
        }));
        match built {
            Ok(Ok(codec)) => {
                self.codec = Some(codec);
                Ok(())
            }
            Ok(Err(error)) => Err(damaged(format!(
                "the Vorbis setup header is damaged: {error}"
            ))),
            Err(_) => Err(damaged("the Vorbis setup header is damaged")),
        }
    }

    fn decode(&mut self, packet: &[u8]) -> Result<(), CodecError> {
        if packet.is_empty() {
            return Ok(());
        }
        if packet[0] & 1 != 0 {
            return Err(damaged(
                "a Vorbis header packet appears among the audio packets",
            ));
        }
        let codec = self.codec.as_mut().expect("started before decoding");
        let scratch = &mut self.scratch;
        let decoded = catch_unwind(AssertUnwindSafe(|| {
            codec
                .decode_ref(&PacketRef::new(0, Timestamp::ZERO, Duration::ZERO, packet))
                .map(|buffer| buffer.copy_to_vec_interleaved::<f32>(scratch))
        }));
        match decoded {
            Ok(Ok(())) => {}
            Ok(Err(error)) => {
                return Err(damaged(format!(
                    "a Vorbis audio packet is damaged: {error}"
                )))
            }
            Err(_) => return Err(damaged("a Vorbis audio packet is damaged")),
        }
        self.pending
            .extend(self.scratch.iter().flat_map(|sample| sample.to_le_bytes()));
        Ok(())
    }

    fn page(&mut self, page: PagePackets, last: bool) -> Result<(), CodecError> {
        let frame_bytes = self.info.spec.frame_bytes();
        self.pending.drain(..self.taken);
        self.taken = 0;
        let start = self.pending.len();
        for packet in &page.packets {
            self.decode(packet)?;
        }
        let frames = ((self.pending.len() - start) / frame_bytes) as u64;
        let Some(granule) = page.granule else {
            return Ok(());
        };
        let keep = match self.position {
            None if last => frames.min(granule),
            None => {
                let early = frames.saturating_sub(granule) as usize * frame_bytes;
                self.pending.drain(start..start + early);
                frames.min(granule)
            }
            Some(position) if granule < position => {
                return Err(damaged(
                    "an Ogg page goes back to an earlier granule position",
                ));
            }
            Some(position) if last => frames.min(granule - position),
            Some(_) => frames,
        };
        self.pending.truncate(start + keep as usize * frame_bytes);
        self.position = Some(granule);
        Ok(())
    }
}

impl PcmDecoder for OggVorbisDecoder {
    fn info(&self) -> &StreamInfo {
        &self.info
    }

    fn tags(&self) -> &AudioTags {
        &self.tags
    }

    fn next_chunk(&mut self, max_frames: usize) -> Result<Option<PcmChunk>, CodecError> {
        if self.codec.is_none() {
            self.start()?;
        }
        let spec = self.info.spec;
        let frame_bytes = spec.frame_bytes();
        loop {
            if self.taken < self.pending.len() {
                let frames = ((self.pending.len() - self.taken) / frame_bytes).min(max_frames);
                let end = self.taken + frames * frame_bytes;
                let data = self.pending[self.taken..end].to_vec();
                self.taken = end;
                return Ok(PcmChunk::new(spec, data));
            }
            if self.finished {
                return Ok(None);
            }
            let page = match self.queued.take() {
                Some(page) => Some(page),
                None => self.reader.next_page(None)?,
            };
            let Some(page) = page else {
                self.finished = true;
                continue;
            };
            let more = if page.last {
                !self.reader.only_zeros_left()?
            } else {
                !self.reader.exhausted()?
            };
            if page.last && more {
                return Err(unsupported(CHAINED));
            }
            let ends_stream = page.last;
            let last = ends_stream || !more;
            self.page(page, last)?;
            self.finished = last;
            self.end_missing = last && !ends_stream;
        }
    }

    fn end_missing(&self) -> bool {
        self.end_missing
    }

    fn working_set_bytes(&self) -> usize {
        self.tables
            + self.headers.len()
            + self.pending.capacity()
            + self.scratch.capacity() * SAMPLE_BYTES
            + self.reader.buffered_bytes()
            + self.tags.text_bytes()
            + self.tags.art_bytes()
    }
}

#[cfg(test)]
mod tests;
