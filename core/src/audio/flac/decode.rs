use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;

use super::super::bytes::{damaged, Bytes};
use super::super::error::CodecError;
use super::super::md5::Md5;
use super::super::metadata::{AudioTags, CoverArt};
use super::super::pcm::{ChannelLayout, PcmChunk, PcmSpec, SampleFormat, SIX_ONE_SIDE_MASK};
use super::super::pipeline::PcmDecoder;
use super::super::stream::{CodecInfo, StreamInfo};
use super::super::tag_text::{number_of, year};
use super::bits::BitReader;
use super::FIXED;

const RATES: [u32; 12] = [
    0, 88_200, 176_400, 192_000, 8_000, 16_000, 22_050, 24_000, 32_000, 44_100, 48_000, 96_000,
];
pub(crate) const CHANNEL_MASK_KEY: &str = "WAVEFORMATEXTENSIBLE_CHANNEL_MASK";
const FRONT_COVER: u32 = 3;
const MAX_BLOCK_BODY: usize = 0xFF_FFFF;
const MAX_CHANNELS: usize = 8;
const MAX_BLOCK: usize = 65_535;
const MAX_ORDER: usize = 32;

struct Stream {
    rate: u32,
    channels: usize,
    bps: u32,
    total: u64,
    max_block: usize,
    shift: u32,
}

pub struct FlacDecoder {
    info: StreamInfo,
    tags: AudioTags,
    bits: BitReader<BufReader<File>>,
    stream: Stream,
    pending: Vec<u8>,
    taken: usize,
    decoded: u64,
    md5: Option<Md5>,
    expected: Option<[u8; 16]>,
    finished: bool,
    channels: Vec<Vec<i64>>,
    residual: Vec<i64>,
    digest_input: Vec<u8>,
    working: usize,
    next_number: Option<u64>,
    end: Option<u64>,
}

fn skip_id3(file: &mut BufReader<File>) -> Result<[u8; 4], CodecError> {
    let mut marker = [0; 4];
    file.read_exact(&mut marker)
        .map_err(|_| damaged("the file is too short to be a FLAC file"))?;
    if &marker[..3] != b"ID3" {
        return Ok(marker);
    }
    let mut rest = [0; 6];
    file.read_exact(&mut rest)
        .map_err(|_| damaged("the ID3 header is cut short"))?;
    let size = rest[2..]
        .iter()
        .fold(0_i64, |size, byte| (size << 7) | i64::from(byte & 0x7F));
    file.seek_relative(size)?;
    file.read_exact(&mut marker)
        .map_err(|_| damaged("the file ends after its ID3 tag"))?;
    Ok(marker)
}

pub(crate) fn channel_mask(comment: &[u8]) -> Option<u32> {
    let mut fields = Bytes::new(comment);
    let vendor = fields.u32_le().ok()? as usize;
    fields.take(vendor).ok()?;
    for _ in 0..fields.u32_le().ok()? {
        let length = fields.u32_le().ok()? as usize;
        let entry = String::from_utf8_lossy(fields.take(length).ok()?);
        if let Some((key, value)) = entry.split_once('=') {
            if key.eq_ignore_ascii_case(CHANNEL_MASK_KEY) {
                let value = value.trim().to_ascii_lowercase();
                return u32::from_str_radix(value.strip_prefix("0x")?, 16).ok();
            }
        }
    }
    None
}

pub(in crate::audio) fn vorbis_tags(body: &[u8], tags: &mut AudioTags) -> Result<(), CodecError> {
    let mut fields = Bytes::new(body);
    let vendor = fields.u32_le()? as usize;
    fields.take(vendor)?;
    let count = fields.u32_le()?;
    let mut track_total = None;
    let mut disc_total = None;
    for _ in 0..count {
        let length = fields.u32_le()? as usize;
        let entry = String::from_utf8_lossy(fields.take(length)?).into_owned();
        let Some((key, value)) = entry.split_once('=') else {
            continue;
        };
        let value = value.trim();
        if value.is_empty() {
            continue;
        }
        let text = || Some(value.to_string());
        match key.to_ascii_uppercase().as_str() {
            "TITLE" => tags.title = tags.title.take().or_else(text),
            "ARTIST" => tags.artist = tags.artist.take().or_else(text),
            "ALBUM" => tags.album = tags.album.take().or_else(text),
            "ALBUMARTIST" => tags.album_artist = tags.album_artist.take().or_else(text),
            "GENRE" => tags.genre = tags.genre.take().or_else(text),
            "COMMENT" | "DESCRIPTION" => tags.comment = tags.comment.take().or_else(text),
            "TRACKNUMBER" => tags.track = tags.track.or_else(|| number_of(value)),
            "DISCNUMBER" => tags.disc = tags.disc.or_else(|| number_of(value)),
            "TRACKTOTAL" | "TOTALTRACKS" => track_total = value.parse::<u32>().ok(),
            "DISCTOTAL" | "TOTALDISCS" => disc_total = value.parse::<u32>().ok(),
            "DATE" | "YEAR" => tags.year = tags.year.or_else(|| year(value)),
            _ => {}
        }
    }
    if let (Some(track), Some(total)) = (tags.track.as_mut(), track_total) {
        track.total.get_or_insert(total);
    }
    if let (Some(disc), Some(total)) = (tags.disc.as_mut(), disc_total) {
        disc.total.get_or_insert(total);
    }
    Ok(())
}

pub(in crate::audio) fn picture(body: &[u8]) -> Result<(u32, CoverArt), CodecError> {
    let mut fields = Bytes::new(body);
    let kind = fields.u32_be()?;
    let mime = fields.u32_be()? as usize;
    let mime = String::from_utf8_lossy(fields.take(mime)?).into_owned();
    let description = fields.u32_be()? as usize;
    fields.take(description)?;
    fields.take(16)?;
    let length = fields.u32_be()? as usize;
    let data = fields.take(length)?.to_vec();
    Ok((kind, CoverArt { mime, data }))
}

pub fn open_flac(path: &Path) -> Result<FlacDecoder, CodecError> {
    let file = File::open(path)?;
    let len = file.metadata()?.len();
    let mut file = BufReader::new(file);
    if &skip_id3(&mut file)? != b"fLaC" {
        return Err(damaged("the file does not start with the fLaC marker"));
    }
    let mut stream_info = None;
    let mut mask = None;
    let mut tags = AudioTags::default();
    let mut cover: Option<(u32, CoverArt)> = None;
    loop {
        let mut header = [0; 4];
        file.read_exact(&mut header)
            .map_err(|_| damaged("the file ends inside its metadata"))?;
        let last = header[0] & 0x80 != 0;
        let kind = header[0] & 0x7F;
        let size =
            usize::from(header[1]) << 16 | usize::from(header[2]) << 8 | usize::from(header[3]);
        if stream_info.is_none() && kind != 0 {
            return Err(damaged("the first metadata block is not STREAMINFO"));
        }
        if matches!(kind, 0 | 4 | 6) {
            let mut body = vec![0; size.min(MAX_BLOCK_BODY)];
            file.read_exact(&mut body)
                .map_err(|_| damaged("the file ends inside a metadata block"))?;
            match kind {
                0 => stream_info = Some(body),
                4 => {
                    let _ = vorbis_tags(&body, &mut tags);
                    mask = mask.or_else(|| channel_mask(&body));
                }
                _ => {
                    if let Ok((kind, art)) = picture(&body) {
                        let better = cover
                            .as_ref()
                            .is_none_or(|(held, _)| *held != FRONT_COVER && kind == FRONT_COVER);
                        if better {
                            cover = Some((kind, art));
                        }
                    }
                }
            }
        } else {
            file.seek_relative(size as i64)?;
        }
        if last {
            break;
        }
    }
    tags.cover = cover.map(|(_, art)| art);

    let body = stream_info.ok_or_else(|| damaged("the file has no STREAMINFO block"))?;
    flac_decoder(file, &body, tags, len, "FLAC", None, mask)
}

pub(in super::super) fn flac_decoder(
    file: BufReader<File>,
    body: &[u8],
    tags: AudioTags,
    len: u64,
    container: &'static str,
    total_override: Option<u64>,
    mask: Option<u32>,
) -> Result<FlacDecoder, CodecError> {
    if body.len() != 34 {
        return Err(damaged("the STREAMINFO block is not 34 bytes long"));
    }
    let mut fields = Bytes::new(body);
    fields.u16_be()?;
    let max_block = usize::from(fields.u16_be()?);
    fields.take(6)?;
    let packed = fields.u64_be()?;
    let digest: [u8; 16] = fields.array()?;
    let rate = (packed >> 44) as u32;
    let channels = ((packed >> 41) & 7) as usize + 1;
    let bps = ((packed >> 36) & 31) as u32 + 1;
    let total = match packed & ((1 << 36) - 1) {
        0 => total_override.unwrap_or(0),
        declared => declared,
    };
    if rate == 0 || max_block < 16 || bps < 4 {
        return Err(damaged("the STREAMINFO block holds impossible values"));
    }
    let (format, shift) = match bps {
        4..=8 => (SampleFormat::U8, 8 - bps),
        9..=16 => (SampleFormat::S16, 16 - bps),
        17..=24 => (SampleFormat::S24, 24 - bps),
        _ => (SampleFormat::S32, 32 - bps),
    };
    let spec = PcmSpec {
        sample_rate: rate,
        layout: ChannelLayout::with_mask(channels as u16, mask.unwrap_or(SIX_ONE_SIDE_MASK))
            .expect("one to eight channels"),
        format,
    };
    let info = StreamInfo {
        container,
        codec: CodecInfo {
            name: "FLAC",
            lossy: false,
        },
        spec,
        total_frames: (total > 0).then_some(total),
        bit_depth: Some(bps as u16),
        bitrate_bps: (total > 0)
            .then(|| u128::from(len) * 8 * u128::from(rate) / u128::from(total))
            .and_then(|bits| u32::try_from(bits).ok()),
    };
    let samples = max_block * channels;
    let working = samples * (8 + 8 + format.bytes() + 4)
        + max_block * 8
        + tags.text_bytes()
        + tags.art_bytes();
    let expected = digest.iter().any(|byte| *byte != 0).then_some(digest);
    Ok(FlacDecoder {
        info,
        tags,
        bits: BitReader::new(file),
        stream: Stream {
            rate,
            channels,
            bps,
            total,
            max_block,
            shift,
        },
        pending: Vec::new(),
        taken: 0,
        decoded: 0,
        md5: expected.map(|_| Md5::new()),
        expected,
        finished: false,
        channels: vec![Vec::new(); channels.min(MAX_CHANNELS)],
        residual: Vec::new(),
        digest_input: Vec::new(),
        working,
        next_number: None,
        end: None,
    })
}

fn utf8_number<R: BufRead>(bits: &mut BitReader<R>) -> Result<u64, CodecError> {
    let first = bits.read(8)? as u8;
    let extra = match first.leading_ones() {
        0 => return Ok(u64::from(first)),
        2..=7 => first.leading_ones() - 1,
        _ => return Err(damaged("a frame number is not valid")),
    };
    let mut value = u64::from(first) & (0x3F >> extra);
    for _ in 0..extra {
        let next = bits.read(8)?;
        if next & 0xC0 != 0x80 {
            return Err(damaged("a frame number is not valid"));
        }
        value = (value << 6) | (next & 0x3F);
    }
    Ok(value)
}

fn residual<R: BufRead>(
    bits: &mut BitReader<R>,
    block: usize,
    order: usize,
    out: &mut Vec<i64>,
) -> Result<(), CodecError> {
    let method = bits.read(2)? as u32;
    if method > 1 {
        return Err(damaged("a residual uses a reserved coding method"));
    }
    let parameter_bits = 4 + method;
    let escape = (1_u64 << parameter_bits) - 1;
    let order_bits = bits.read(4)? as u32;
    let partitions = 1_usize << order_bits;
    if !block.is_multiple_of(partitions) || (block >> order_bits) < order {
        return Err(damaged("a residual has an impossible partition order"));
    }
    out.clear();
    for partition in 0..partitions {
        let count = (block >> order_bits) - if partition == 0 { order } else { 0 };
        let parameter = bits.read(parameter_bits)?;
        if parameter == escape {
            let width = bits.read(5)? as u32;
            for _ in 0..count {
                out.push(if width == 0 { 0 } else { bits.signed(width)? });
            }
            continue;
        }
        let parameter = parameter as u32;
        for _ in 0..count {
            let quotient = bits.unary()?;
            if quotient >= 1 << 32 {
                return Err(damaged("a residual value is out of range"));
            }
            let value = (quotient << parameter) | bits.read(parameter)?;
            out.push(((value >> 1) as i64) ^ -((value & 1) as i64));
        }
    }
    Ok(())
}

impl FlacDecoder {
    pub(in super::super) fn ending_at(mut self, end: u64) -> Self {
        self.end = Some(end);
        self
    }

    fn subframe(&mut self, channel: usize, bps: u32, block: usize) -> Result<(), CodecError> {
        let bits = &mut self.bits;
        let out = &mut self.channels[channel];
        out.clear();
        if bits.read(1)? != 0 {
            return Err(damaged("a subframe header has a non-zero padding bit"));
        }
        let kind = bits.read(6)? as usize;
        let wasted = if bits.read(1)? == 1 {
            bits.unary()? as u32 + 1
        } else {
            0
        };
        if wasted >= bps {
            return Err(damaged("a subframe wastes every bit of its samples"));
        }
        let width = bps - wasted;
        let limit = 1_i64 << (width - 1);
        let (low, high) = (-limit, limit - 1);
        match kind {
            0 => {
                let value = bits.signed(width)?;
                out.resize(block.min(MAX_BLOCK), value);
            }
            1 => {
                for _ in 0..block {
                    out.push(bits.signed(width)?);
                }
            }
            8..=15 | 32..=63 => {
                let (order, coefficients, shift) = if kind < 16 {
                    let order = kind - 8;
                    if order > 4 {
                        return Err(damaged("a subframe uses a reserved fixed order"));
                    }
                    for _ in 0..order {
                        out.push(bits.signed(width)?);
                    }
                    (order, FIXED[order].to_vec(), 0)
                } else {
                    let order = kind - 31;
                    if order > block {
                        return Err(damaged("a subframe predictor is longer than its block"));
                    }
                    for _ in 0..order {
                        out.push(bits.signed(width)?);
                    }
                    let precision = bits.read(4)? as u32 + 1;
                    if precision == 16 {
                        return Err(damaged("a subframe uses a reserved coefficient precision"));
                    }
                    let shift = bits.signed(5)?;
                    if shift < 0 {
                        return Err(damaged("a subframe uses a negative shift"));
                    }
                    let mut coefficients = Vec::with_capacity(order.min(MAX_ORDER));
                    for _ in 0..order {
                        coefficients.push(bits.signed(precision)?);
                    }
                    (order, coefficients, shift as u32)
                };
                if order > block {
                    return Err(damaged("a subframe predictor is longer than its block"));
                }
                residual(bits, block, order, &mut self.residual)?;
                for index in order..block {
                    let mut sum = 0_i64;
                    for (tap, coefficient) in coefficients.iter().enumerate() {
                        sum = sum.wrapping_add(coefficient.wrapping_mul(out[index - 1 - tap]));
                    }
                    let value = self.residual[index - order].wrapping_add(sum >> shift);
                    if !(low..=high).contains(&value) {
                        return Err(damaged(
                            "a decoded sample is outside the bit depth the file declares",
                        ));
                    }
                    out.push(value);
                }
            }
            _ => return Err(damaged("a subframe uses a reserved type")),
        }
        if wasted > 0 {
            out.iter_mut().for_each(|value| *value <<= wasted);
        }
        Ok(())
    }

    fn frame(&mut self) -> Result<bool, CodecError> {
        if self.bits.at_end(self.end)? {
            return Ok(false);
        }
        self.bits.start_frame();
        let sync = self.bits.read(16)?;
        if sync >> 2 != 0x3FFE || sync & 2 != 0 {
            return Err(damaged("a frame does not start with the FLAC sync code"));
        }
        let block_code = self.bits.read(4)?;
        let rate_code = self.bits.read(4)? as usize;
        let channel_code = self.bits.read(4)? as usize;
        let size_code = self.bits.read(3)?;
        if self.bits.read(1)? != 0 {
            return Err(damaged("a frame header has a non-zero reserved bit"));
        }
        let number = utf8_number(&mut self.bits)?;
        let block = match block_code {
            0 => return Err(damaged("a frame uses a reserved block size")),
            1 => 192,
            2..=5 => 576 << (block_code - 2),
            6 => self.bits.read(8)? as usize + 1,
            7 => self.bits.read(16)? as usize + 1,
            _ => 256 << (block_code - 8),
        };
        let rate = match rate_code {
            0 => self.stream.rate,
            1..=11 => RATES[rate_code],
            12 => self.bits.read(8)? as u32 * 1000,
            13 => self.bits.read(16)? as u32,
            14 => self.bits.read(16)? as u32 * 10,
            _ => return Err(damaged("a frame uses a reserved sample rate code")),
        };
        let expected_crc = self.bits.crc8();
        if self.bits.read(8)? as u8 != expected_crc {
            return Err(damaged("a frame header fails its checksum"));
        }
        let bps = match size_code {
            0 => self.stream.bps,
            1 => 8,
            2 => 12,
            4 => 16,
            5 => 20,
            6 => 24,
            7 => 32,
            _ => return Err(damaged("a frame uses a reserved sample size")),
        };
        let (channels, side) = match channel_code {
            0..=7 => (channel_code + 1, None),
            8 => (2, Some(1)),
            9 => (2, Some(0)),
            10 => (2, Some(1)),
            _ => return Err(damaged("a frame uses a reserved channel assignment")),
        };
        if rate != self.stream.rate
            || bps != self.stream.bps
            || channels != self.stream.channels
            || block > self.stream.max_block
        {
            return Err(damaged(
                "a frame disagrees with the stream properties in STREAMINFO",
            ));
        }
        let unverifiable = self.stream.total == 0 && self.expected.is_none();
        if unverifiable && self.next_number.is_some_and(|next| next != number) {
            return Err(damaged("a frame is missing, repeated or out of order"));
        }
        let step = if sync & 1 == 1 { block as u64 } else { 1 };
        self.next_number = Some(number.saturating_add(step));
        if self.stream.total > 0 && self.decoded + block as u64 > self.stream.total {
            return Err(damaged("the file holds more samples than it declares"));
        }
        for channel in 0..channels {
            let width = bps + u32::from(side == Some(channel));
            self.subframe(channel, width, block)?;
        }
        let (left, right) = self.channels.split_at_mut(1);
        match channel_code {
            8 => {
                for (l, s) in left[0].iter().zip(right[0].iter_mut()) {
                    *s = l.wrapping_sub(*s);
                }
            }
            9 => {
                for (s, r) in left[0].iter_mut().zip(right[0].iter()) {
                    *s = r.wrapping_add(*s);
                }
            }
            10 => {
                for (m, s) in left[0].iter_mut().zip(right[0].iter_mut()) {
                    let mid = (*m << 1) | (*s & 1);
                    *m = mid.wrapping_add(*s) >> 1;
                    *s = mid.wrapping_sub(*s) >> 1;
                }
            }
            _ => {}
        }
        self.bits.align()?;
        let expected_crc = self.bits.crc16();
        if self.bits.read(16)? as u16 != expected_crc {
            return Err(damaged("a frame fails its checksum"));
        }
        self.emit(block)?;
        self.decoded += block as u64;
        Ok(true)
    }

    fn emit(&mut self, block: usize) -> Result<(), CodecError> {
        let bps = self.stream.bps;
        let limit = 1_i64 << (bps - 1);
        let digest_bytes = bps.div_ceil(8) as usize;
        let container = self.info.spec.format.bytes();
        self.pending.clear();
        self.taken = 0;
        self.digest_input.clear();
        for index in 0..block {
            for channel in &self.channels {
                let value = channel[index];
                if !(-limit..limit).contains(&value) {
                    return Err(damaged(
                        "a decoded sample is outside the bit depth the file declares",
                    ));
                }
                self.digest_input
                    .extend_from_slice(&value.to_le_bytes()[..digest_bytes]);
                let widened = value << self.stream.shift;
                if container == 1 {
                    self.pending.push((widened + 128) as u8);
                } else {
                    self.pending
                        .extend_from_slice(&widened.to_le_bytes()[..container]);
                }
            }
        }
        if let Some(md5) = self.md5.as_mut() {
            md5.update(&self.digest_input);
        }
        Ok(())
    }

    fn finish(&mut self) -> Result<(), CodecError> {
        self.finished = true;
        if self.stream.total > 0 && self.decoded != self.stream.total {
            return Err(damaged(format!(
                "the file ends after {} of the {} samples it declares",
                self.decoded, self.stream.total
            )));
        }
        if let (Some(md5), Some(expected)) = (self.md5.take(), self.expected) {
            if md5.finish() != expected {
                return Err(damaged(
                    "the decoded audio does not match the MD5 signature stored in the file",
                ));
            }
        }
        Ok(())
    }
}

impl PcmDecoder for FlacDecoder {
    fn info(&self) -> &StreamInfo {
        &self.info
    }

    fn tags(&self) -> &AudioTags {
        &self.tags
    }

    fn next_chunk(&mut self, max_frames: usize) -> Result<Option<PcmChunk>, CodecError> {
        let spec = self.info.spec;
        loop {
            if self.taken < self.pending.len() {
                let frame_bytes = spec.frame_bytes();
                let frames = ((self.pending.len() - self.taken) / frame_bytes).min(max_frames);
                let end = self.taken + frames * frame_bytes;
                let data = self.pending[self.taken..end].to_vec();
                self.taken = end;
                return Ok(PcmChunk::new(spec, data));
            }
            if self.finished {
                return Ok(None);
            }
            let complete = self.stream.total > 0 && self.decoded >= self.stream.total;
            if complete || !self.frame()? {
                self.finish()?;
                return Ok(None);
            }
        }
    }

    fn has_trailing_data(&mut self) -> bool {
        !matches!(self.frame(), Ok(false))
    }

    fn working_set_bytes(&self) -> usize {
        self.working
    }
}
