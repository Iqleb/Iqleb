use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, VecDeque};
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use super::super::codec_config::{colour_from_vpcc, flac_from_dfla, opus_head_from_dops};
use super::super::container::Container;
use super::super::error::{CodecError, StructureLimit};
use super::super::limits::{StructureGuard, VideoLimits, MAX_PACKET_BYTES};
use super::super::packet::Packet;
use super::super::pipeline::Demuxer;
use super::super::stream::{
    AudioParams, Chapter, Codec, ColorRange, ContainerInfo, EditSegment, FrameRate, Hdr,
    MasteringDisplay, Rotation, StreamConfig, StreamDetail, StreamInfo, VideoParams,
};
use super::super::timestamp::{rescale, Timebase};
use super::boxes::{
    children, damaged, descriptor_len, find, header, listed, reserved, step, take_room, Cursor,
    FourCc,
};
use super::language::language;
use super::metadata;
use crate::convert::resources::memory_share;
use crate::document_security::expansion_ceiling;
use crate::iso_bmff::tables::{
    chunk_offsets, edit_list, sample_sizes, sample_to_chunk, time_to_sample, TableFault,
};

const MAX_MOOV_BYTES: u64 = 1 << 30;
const MAX_FRAGMENT_HEADER_BYTES: u64 = 64 << 20;
const SAMPLE_BYTES: usize = std::mem::size_of::<Sample>();
const FRAGMENT_SAMPLE_BYTES: usize = 3 * std::mem::size_of::<(usize, Sample)>();
const RUN_BYTES: usize = 3 * std::mem::size_of::<&[u8]>();

#[derive(Debug, Clone, Copy)]
struct Sample {
    offset: u64,
    size: u32,
    duration: u32,
    dts: i64,
    cto: i64,
    sync: bool,
}

#[derive(Default)]
struct Entry {
    fourcc: FourCc,
    codec: Option<Codec>,
    config: Vec<u8>,
    width: u32,
    height: u32,
    channels: u16,
    sample_rate: u32,
    colour: Option<(u8, u8, u8, Option<bool>)>,
    mastering: Option<MasteringDisplay>,
    light: Option<(u16, u16)>,
    dolby_vision: Option<Vec<u8>>,
    bitrate: Option<u64>,
    protected: bool,
}

impl Entry {
    fn decodes_like(&self, other: &Self) -> bool {
        self.fourcc == other.fourcc
            && self.codec == other.codec
            && self.config == other.config
            && (self.width, self.height) == (other.width, other.height)
            && (self.channels, self.sample_rate) == (other.channels, other.sample_rate)
    }
}

#[derive(Default)]
struct Trex {
    duration: u32,
    size: u32,
    flags: u32,
    description: u32,
}

#[derive(Default)]
struct Trak {
    id: u32,
    rotation: Option<Rotation>,
    timescale: u32,
    duration: u64,
    language: Option<String>,
    handler: FourCc,
    edits: Vec<(u64, i64, i16, i16)>,
    entry: Option<Entry>,
    stts: Vec<(u32, u32)>,
    ctts: Vec<(u32, i32)>,
    stss: Option<Vec<u32>>,
    stsc: Vec<(u32, u32)>,
    mixed: bool,
    last_description: u32,
    sizes: Vec<u32>,
    constant_size: Option<(u32, u32)>,
    chunks: Vec<u64>,
    sample_count: u64,
    skipped_tables: bool,
    room: usize,
}

struct Track {
    stream: usize,
    trex: Trex,
    mixed: bool,
    next_dts: i64,
    decode_shift: i64,
    settled: bool,
}

pub struct BmffDemuxer {
    file: BufReader<File>,
    position: u64,
    file_len: u64,
    info: ContainerInfo,
    tracks: Vec<Track>,
    lanes: Vec<VecDeque<Sample>>,
    heads: BinaryHeap<Reverse<(u64, usize)>>,
    queued: usize,
    skipped: Vec<bool>,
    fragment_samples: u64,
    by_id: HashMap<u32, usize>,
    sample_bytes: u64,
    fragments: VecDeque<(u64, u64)>,
    guard: StructureGuard,
    table_bytes: usize,
    budget: usize,
}

fn io(error: std::io::Error) -> CodecError {
    CodecError::Io(error)
}

fn rotation_from_matrix(m: &[i32; 9]) -> Option<Rotation> {
    const ONE: i32 = 0x1_0000;
    match (m[0], m[1], m[3], m[4]) {
        (ONE, 0, 0, ONE) => Some(Rotation::None),
        (0, ONE, n, 0) if n == -ONE => Some(Rotation::Quarter),
        (n, 0, 0, d) if n == -ONE && d == -ONE => Some(Rotation::Half),
        (0, n, ONE, 0) if n == -ONE => Some(Rotation::ThreeQuarters),
        _ => None,
    }
}

fn reduce(num: u64, den: u64) -> Option<(u32, u32)> {
    fn gcd(a: u64, b: u64) -> u64 {
        if b == 0 {
            a
        } else {
            gcd(b, a % b)
        }
    }
    if num == 0 || den == 0 {
        return None;
    }
    let g = gcd(num, den);
    Some((u32::try_from(num / g).ok()?, u32::try_from(den / g).ok()?))
}

fn esds(body: &[u8], entry: &mut Entry, video: bool) -> Result<(), CodecError> {
    let mut c = Cursor::new(body);
    c.full_box()?;
    if c.u8()? != 3 {
        return Ok(());
    }
    descriptor_len(&mut c)?;
    c.u16()?;
    let flags = c.u8()?;
    if flags & 0x80 != 0 {
        c.u16()?;
    }
    if flags & 0x40 != 0 {
        let len = c.u8()?;
        c.skip(usize::from(len))?;
    }
    if flags & 0x20 != 0 {
        c.u16()?;
    }
    if c.u8()? != 4 {
        return Ok(());
    }
    descriptor_len(&mut c)?;
    let object = c.u8()?;
    c.skip(4)?;
    c.u32()?;
    let average = c.u32()?;
    if average > 0 {
        entry.bitrate = Some(u64::from(average));
    }
    if c.remaining() > 0 && c.u8()? == 5 {
        let len = descriptor_len(&mut c)?;
        entry.config = c.bytes(len.min(c.remaining()))?.to_vec();
    }
    entry.codec = Some(match (video, object) {
        (true, 0x20) => Codec::Mpeg4Visual,
        (true, 0x60..=0x65) => Codec::Mpeg2Video,
        (true, 0x6A) => Codec::Other("MPEG-1 video".to_string()),
        (false, 0x40 | 0x66..=0x68) => Codec::Aac,
        (false, 0x69 | 0x6B) => Codec::Mp3,
        (_, other) => Codec::Other(format!("MPEG-4 object 0x{other:02X}")),
    });
    Ok(())
}

fn entry_children(
    data: &[u8],
    entry: &mut Entry,
    video: bool,
    guard: &mut StructureGuard,
) -> Result<(), CodecError> {
    children(data, guard, |kind, body, guard| {
        match &kind {
            b"avcC" | b"hvcC" | b"av1C" | b"vpcC" | b"dac3" | b"dec3" => {
                entry.config = body.to_vec()
            }
            b"esds" => esds(body, entry, video)?,
            b"wave" => entry_children(body, entry, video, guard)?,
            b"dOps" => {
                entry.config = opus_head_from_dops(body).ok_or_else(|| damaged("dOps"))?;
            }
            b"dfLa" => entry.config = flac_from_dfla(body.get(4..).unwrap_or_default()),
            b"alac" if body.len() >= 28 => entry.config = body[4..28].to_vec(),
            b"d263" | b"damr" => entry.config = body.to_vec(),
            b"sinf" => children(body, guard, |kind, body, _| {
                if &kind == b"schm" && body.get(4..8) == Some(b"itun") {
                    entry.protected = true;
                }
                Ok(())
            })?,
            b"dvcC" | b"dvvC" => entry.dolby_vision = Some(body.to_vec()),
            b"colr" if body.len() >= 11 && &body[..4] == b"nclx" => {
                entry.colour = Some((body[5], body[7], body[9], Some(body[10] & 0x80 != 0)));
            }
            b"colr" if body.len() >= 10 && &body[..4] == b"nclc" => {
                entry.colour = Some((body[5], body[7], body[9], None));
            }
            b"mdcv" if body.len() >= 24 => {
                let u16_at = |i: usize| u16::from_be_bytes([body[i], body[i + 1]]);
                let u32_at =
                    |i: usize| u32::from_be_bytes([body[i], body[i + 1], body[i + 2], body[i + 3]]);
                entry.mastering = Some(MasteringDisplay {
                    primaries: [
                        (u16_at(8), u16_at(10)),
                        (u16_at(0), u16_at(2)),
                        (u16_at(4), u16_at(6)),
                    ],
                    white_point: (u16_at(12), u16_at(14)),
                    max_luminance: u32_at(16),
                    min_luminance: u32_at(20),
                });
            }
            b"clli" if body.len() >= 4 => {
                entry.light = Some((
                    u16::from_be_bytes([body[0], body[1]]),
                    u16::from_be_bytes([body[2], body[3]]),
                ));
            }
            b"btrt" if body.len() >= 12 => {
                let average = u32::from_be_bytes([body[8], body[9], body[10], body[11]]);
                if average > 0 {
                    entry.bitrate = Some(u64::from(average));
                }
            }
            _ => {}
        }
        Ok(())
    })
}

fn sample_entry(
    c: &mut Cursor<'_>,
    handler: &FourCc,
    guard: &mut StructureGuard,
) -> Result<Entry, CodecError> {
    let (fourcc, len) = header(c)?;
    let body = c.bytes(len)?;
    if matches!(&fourcc, b"drms" | b"drmi") {
        return Err(CodecError::Protected("FairPlay"));
    }
    let mut entry = Entry {
        fourcc,
        ..Entry::default()
    };
    let mut e = Cursor::new(body);
    e.skip(8)?;
    match handler {
        b"vide" => {
            e.skip(16)?;
            entry.width = u32::from(e.u16()?);
            entry.height = u32::from(e.u16()?);
            e.skip(50)?;
            entry.codec = match &fourcc {
                b"avc1" | b"avc3" => Some(Codec::H264),
                b"hvc1" | b"hev1" => Some(Codec::Hevc),
                b"av01" => Some(Codec::Av1),
                b"vp09" => Some(Codec::Vp9),
                b"vp08" => Some(Codec::Vp8),
                b"s263" => Some(Codec::H263),
                _ => None,
            };
            entry_children(e.rest(), &mut entry, true, guard)?;
        }
        b"soun" => {
            let version = e.u16()?;
            e.skip(6)?;
            entry.channels = e.u16()?;
            e.skip(6)?;
            entry.sample_rate = e.u32()? >> 16;
            match version {
                1 => e.skip(16)?,
                2 => {
                    e.skip(4)?;
                    entry.sample_rate = f64::from_bits(e.u64()?) as u32;
                    entry.channels = u16::try_from(e.u32()?).unwrap_or(0);
                    e.skip(20)?;
                }
                _ => {}
            }
            entry.codec = match &fourcc {
                b"Opus" => Some(Codec::Opus),
                b"fLaC" => Some(Codec::Flac),
                b"alac" => Some(Codec::Alac),
                b".mp3" | b"ms\0\x55" => Some(Codec::Mp3),
                b"ac-3" => Some(Codec::Ac3),
                b"ec-3" => Some(Codec::Eac3),
                b"samr" => Some(Codec::AmrNb),
                b"sawb" => Some(Codec::AmrWb),
                _ => None,
            };
            entry_children(e.rest(), &mut entry, false, guard)?;
            if entry.codec == Some(Codec::Alac) && entry.config.len() == 24 {
                let config = &entry.config;
                entry.channels = u16::from(config[9]);
                entry.sample_rate =
                    u32::from_be_bytes([config[20], config[21], config[22], config[23]]);
            }
        }
        b"text" | b"sbtl" if &fourcc == b"tx3g" => {
            entry.codec = Some(Codec::TimedText);
            entry.config = e.rest().to_vec();
        }
        _ => {}
    }
    if entry.protected {
        return Err(CodecError::Protected("FairPlay"));
    }
    if entry.codec.is_none() {
        let name: String = fourcc
            .iter()
            .map(|b| char::from(*b))
            .collect::<String>()
            .trim()
            .to_string();
        entry.codec = Some(Codec::Other(name));
    }
    Ok(entry)
}

fn sample_entries(
    stsd: &[u8],
    handler: &FourCc,
    guard: &mut StructureGuard,
) -> Result<(Option<Entry>, bool), CodecError> {
    let mut c = Cursor::new(stsd);
    c.full_box()?;
    let count = c.u32()?;
    if count == 0 {
        return Ok((None, false));
    }
    let first = sample_entry(&mut c, handler, guard)?;
    let mixed = first.codec != Some(Codec::TimedText)
        && (1..count).any(|_| {
            let mut probe = *guard;
            sample_entry(&mut c, handler, &mut probe)
                .map_or(true, |other| !other.decodes_like(&first))
        });
    Ok((Some(first), mixed))
}

fn table_fault(fault: TableFault) -> CodecError {
    match fault {
        TableFault::NoVersion | TableFault::NoCount => damaged("a box ends early"),
        TableFault::Overcount => damaged("a table declares more entries than it holds"),
    }
}

fn stbl(
    data: &[u8],
    trak: &mut Trak,
    limits: &VideoLimits,
    guard: &mut StructureGuard,
) -> Result<(), CodecError> {
    let handler = trak.handler;
    let mut sizes_body = None;
    children(data, guard, |kind, body, guard| {
        let mut c = Cursor::new(body);
        match &kind {
            b"stsd" => {
                (trak.entry, trak.mixed) = sample_entries(body, &handler, guard)?;
            }
            b"stsz" | b"stz2" => sizes_body = Some((kind, body)),
            b"stts" => {
                trak.stts = listed(time_to_sample(body).map_err(table_fault)?.1, &mut trak.room)?;
            }
            b"ctts" => {
                c.full_box()?;
                take_room(&mut trak.room, body.len())?;
                trak.ctts = c.entries(8, |c| Ok((c.u32()?, c.i32()?)))?;
            }
            b"stss" => {
                c.full_box()?;
                take_room(&mut trak.room, body.len())?;
                trak.stss = Some(c.entries(4, Cursor::u32)?);
            }
            b"stsc" => {
                let rows = sample_to_chunk(body).map_err(table_fault)?.1;
                let last = &mut trak.last_description;
                let runs = rows.map(|(first, per, description)| {
                    *last = description.max(*last);
                    (first, per)
                });
                trak.stsc = listed(runs, &mut trak.room)?;
            }
            b"stco" | b"co64" => {
                let offsets = chunk_offsets(body, &kind == b"co64")
                    .map_err(table_fault)?
                    .1;
                trak.chunks = listed(offsets, &mut trak.room)?;
            }
            _ => {}
        }
        Ok(())
    })?;
    if trak.mixed && trak.last_description > 1 {
        if let Some(entry) = &mut trak.entry {
            let name = String::from_utf8_lossy(&entry.fourcc);
            entry.codec = Some(Codec::Other(format!(
                "{} with several sample descriptions",
                name.trim_end()
            )));
        }
    }
    let Some((kind, body)) = sizes_body else {
        return Ok(());
    };
    if &kind == b"stsz" {
        let stsz = sample_sizes(body).map_err(table_fault)?;
        trak.sample_count = u64::from(stsz.count);
        if u64::from(stsz.count) > limits.max_packets {
            trak.skipped_tables = true;
            return Ok(());
        }
        if stsz.fixed != 0 {
            trak.constant_size = Some((stsz.fixed, stsz.count));
        } else {
            if !stsz.fits() {
                return Err(damaged("a table declares more entries than it holds"));
            }
            trak.sizes = listed(stsz.sizes(), &mut trak.room)?;
        }
    } else {
        let mut c = Cursor::new(body);
        c.full_box()?;
        c.skip(3)?;
        let field = c.u8()?;
        let count = c.u32()?;
        trak.sample_count = u64::from(count);
        if u64::from(count) > limits.max_packets {
            trak.skipped_tables = true;
            return Ok(());
        }
        let bits = usize::from(field);
        if !matches!(bits, 4 | 8 | 16)
            || (count as usize).saturating_mul(bits).div_ceil(8) > c.remaining()
        {
            return Err(damaged("stz2"));
        }
        let raw = c.rest();
        let sizes = (0..count as usize).map(|i| match bits {
            4 => u32::from((raw[i / 2] >> if i % 2 == 0 { 4 } else { 0 }) & 0xF),
            8 => u32::from(raw[i]),
            _ => u32::from(u16::from_be_bytes([raw[2 * i], raw[2 * i + 1]])),
        });
        trak.sizes = listed(sizes, &mut trak.room)?;
    }
    Ok(())
}

fn declared_duration(c: &mut Cursor<'_>, version: u8) -> Result<u64, CodecError> {
    let unknown = if version == 1 {
        u64::MAX
    } else {
        u64::from(u32::MAX)
    };
    let duration = c.sized(version)?;
    Ok(if duration == unknown { 0 } else { duration })
}

fn trak(
    data: &[u8],
    quicktime: bool,
    limits: &VideoLimits,
    guard: &mut StructureGuard,
    room: usize,
) -> Result<Trak, CodecError> {
    let mut trak = Trak {
        room,
        ..Trak::default()
    };
    children(data, guard, |kind, body, guard| {
        let mut c = Cursor::new(body);
        match &kind {
            b"tkhd" => {
                let (version, _) = c.full_box()?;
                c.skip(if version == 1 { 16 } else { 8 })?;
                trak.id = c.u32()?;
                c.skip(4)?;
                c.sized(version)?;
                c.skip(16)?;
                let mut matrix = [0_i32; 9];
                for value in &mut matrix {
                    *value = c.i32()?;
                }
                trak.rotation = rotation_from_matrix(&matrix);
            }
            b"edts" => {
                if let Some(elst) = find(body, b"elst", guard)? {
                    trak.edits = listed(edit_list(elst).map_err(table_fault)?.1, &mut trak.room)?;
                }
            }
            b"mdia" => {
                if let Some(hdlr) = find(body, b"hdlr", guard)? {
                    let mut c = Cursor::new(hdlr);
                    c.full_box()?;
                    c.u32()?;
                    trak.handler = c.array()?;
                }
                if let Some(mdhd) = find(body, b"mdhd", guard)? {
                    let mut c = Cursor::new(mdhd);
                    let (version, _) = c.full_box()?;
                    c.skip(if version == 1 { 16 } else { 8 })?;
                    trak.timescale = c.u32()?;
                    trak.duration = declared_duration(&mut c, version)?;
                    trak.language = language(c.u16()?, quicktime);
                }
                if let Some(minf) = find(body, b"minf", guard)? {
                    if let Some(table) = find(minf, b"stbl", guard)? {
                        stbl(table, &mut trak, limits, guard)?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    })?;
    Ok(trak)
}

fn expand(trak: &Trak, file_len: u64, held: usize) -> Result<(VecDeque<Sample>, i64), CodecError> {
    let count = trak.sample_count as usize;
    let mut samples = VecDeque::from(reserved(count, held)?);
    let mut durations = trak
        .stts
        .iter()
        .flat_map(|(n, delta)| (0..*n).map(move |_| *delta));
    let mut offsets = trak
        .ctts
        .iter()
        .flat_map(|(n, offset)| (0..*n).map(move |_| *offset));
    let mut syncs = trak.stss.as_ref().map(|list| list.iter().peekable());
    let mut chunk_runs = trak.stsc.iter().peekable();
    let mut per_chunk = 0_u32;
    let mut dts = 0_i64;
    let mut index = 0_usize;
    for (chunk_index, chunk_offset) in trak.chunks.iter().enumerate() {
        let chunk_number = chunk_index as u32 + 1;
        while let Some((first, per)) = chunk_runs.peek() {
            if *first > chunk_number {
                break;
            }
            per_chunk = *per;
            chunk_runs.next();
        }
        let mut offset = *chunk_offset;
        for _ in 0..per_chunk {
            if index >= count {
                break;
            }
            let size = match trak.constant_size {
                Some((size, _)) => size,
                None => trak.sizes[index],
            };
            let end = offset.saturating_add(u64::from(size));
            if end > file_len {
                return Err(damaged("a sample lies beyond the end of the file"));
            }
            let duration = durations.next().unwrap_or(0);
            let number = index as u32 + 1;
            let sync = match &mut syncs {
                None => true,
                Some(list) => {
                    while list.next_if(|n| **n < number).is_some() {}
                    list.next_if(|n| **n == number).is_some()
                }
            };
            samples.push_back(Sample {
                offset,
                size,
                duration,
                dts,
                cto: i64::from(offsets.next().unwrap_or(0)),
                sync,
            });
            dts = dts.saturating_add(i64::from(duration));
            offset = end;
            index += 1;
        }
    }
    if index < count {
        return Err(damaged("the sample table lists fewer chunks than samples"));
    }
    let shift = samples
        .iter()
        .map(|sample| sample.cto)
        .min()
        .unwrap_or(0)
        .min(0);
    if shift < 0 {
        for sample in &mut samples {
            sample.dts = sample.dts.saturating_add(shift);
            sample.cto -= shift;
        }
    }
    Ok((samples, dts + shift))
}

fn settle_decode_shifts(tracks: &mut [Track], samples: &[(usize, Sample)]) {
    for (stream, sample) in samples {
        let track = &mut tracks[*stream];
        if !track.settled {
            track.decode_shift = track.decode_shift.min(sample.cto);
        }
    }
    for (stream, _) in samples {
        tracks[*stream].settled = true;
    }
}

fn frame_rate(trak: &Trak) -> FrameRate {
    let timescale = u64::from(trak.timescale);
    let mut runs = trak.stts.iter().filter(|(n, _)| *n > 0);
    let mut first = runs.clone();
    let constant = match (first.next(), first.next(), first.next()) {
        (Some((_, delta)), None | Some((1, _)), None) => Some(*delta),
        _ => None,
    };
    if let Some((num, den)) = constant.and_then(|delta| reduce(timescale, u64::from(delta))) {
        return FrameRate::Constant { num, den };
    }
    let samples: u64 = runs.clone().map(|(n, _)| u64::from(*n)).sum();
    let total = runs.try_fold(0_u64, |total, (n, d)| {
        total.checked_add(u64::from(*n) * u64::from(*d))
    });
    FrameRate::Variable {
        average: samples
            .checked_mul(timescale)
            .zip(total)
            .and_then(|(num, den)| reduce(num, den)),
    }
}

fn stream_info(trak: &mut Trak, movie_timescale: u32) -> Option<StreamInfo> {
    let timebase = Timebase::new(1, trak.timescale)?;
    let entry = trak.entry.as_ref();
    let codec = entry
        .and_then(|e| e.codec.clone())
        .unwrap_or_else(|| Codec::Other("none".to_string()));
    let detail = match (&trak.handler, entry) {
        (b"vide", Some(entry)) => {
            let colour = entry.colour.or_else(|| match codec {
                Codec::Vp8 | Codec::Vp9 => colour_from_vpcc(&entry.config),
                _ => None,
            });
            let (primaries, transfer, matrix, full) = colour.unwrap_or((2, 2, 2, None));
            let color_range = match full {
                None => ColorRange::Unspecified,
                Some(true) => ColorRange::Full,
                Some(false) => ColorRange::Limited,
            };
            StreamDetail::Video(VideoParams {
                width: entry.width,
                height: entry.height,
                frame_rate: frame_rate(trak),
                rotation: trak.rotation.unwrap_or(Rotation::None),
                color_range,
                primaries,
                transfer,
                matrix,
                hdr: Hdr {
                    pq: transfer == 16,
                    hlg: transfer == 18,
                    mastering_display: entry.mastering.is_some(),
                    content_light_level: entry.light.is_some(),
                    dolby_vision: entry.dolby_vision.is_some(),
                },
            })
        }
        (b"soun", Some(entry)) => StreamDetail::Audio(AudioParams {
            sample_rate: entry.sample_rate,
            channels: entry.channels,
        }),
        (b"subt" | b"text" | b"sbtl" | b"clcp", _) => StreamDetail::Subtitle,
        _ => StreamDetail::Data,
    };
    let movie = Timebase::new(1, movie_timescale.max(1))?;
    let edit_list = std::mem::take(&mut trak.edits)
        .into_iter()
        .map(|(duration, media_time, rate_num, rate_den)| EditSegment {
            media_time,
            duration: rescale(i64::try_from(duration).unwrap_or(i64::MAX), movie, timebase).max(0)
                as u64,
            rate_num,
            rate_den,
        })
        .collect();
    Some(StreamInfo {
        codec,
        timebase,
        bitrate_bps: entry.and_then(|e| e.bitrate),
        declared_packets: Some(trak.sample_count),
        edit_list,
        detail,
        config: StreamConfig {
            codec_private: entry.map(|e| e.config.clone()).unwrap_or_default(),
            sample_entry: entry.map(|e| e.fourcc),
            language: trak.language.clone(),
            mastering_display: entry.and_then(|e| e.mastering),
            light_level: entry.and_then(|e| e.light),
            dolby_vision: entry.and_then(|e| e.dolby_vision.clone()),
            codec_delay_ns: None,
        },
    })
}

fn chapters(chpl: &[u8], duration: Option<u64>) -> Result<Vec<Chapter>, CodecError> {
    let mut c = Cursor::new(chpl);
    let (version, _) = c.full_box()?;
    if version == 1 {
        c.u32()?;
    }
    let count = c.u8()?;
    let mut starts = Vec::new();
    for _ in 0..count {
        let start = c.u64()? / 10;
        let len = usize::from(c.u8()?);
        let title = String::from_utf8_lossy(c.bytes(len)?).into_owned();
        starts.push((start, title));
    }
    Ok(starts
        .iter()
        .enumerate()
        .map(|(i, (start, title))| Chapter {
            start_micros: *start,
            end_micros: starts
                .get(i + 1)
                .map(|(next, _)| *next)
                .or(duration)
                .unwrap_or(*start),
            title: (!title.is_empty()).then(|| title.clone()),
        })
        .collect())
}

impl BmffDemuxer {
    pub fn open(path: &Path, limits: &VideoLimits) -> Result<Self, CodecError> {
        let mut file = BufReader::with_capacity(1 << 16, File::open(path).map_err(io)?);
        let file_len = file.get_ref().metadata().map_err(io)?.len();
        let mut guard = StructureGuard::new(limits);
        let mut brand = None;
        let mut moov = None;
        let mut fragments = VecDeque::new();
        let mut position = 0_u64;
        while position + 8 <= file_len {
            guard.element()?;
            file.seek(SeekFrom::Start(position)).map_err(io)?;
            let mut head = [0_u8; 8];
            file.read_exact(&mut head).map_err(io)?;
            let kind: FourCc = head[4..8].try_into().unwrap_or_default();
            let (size, header_len) =
                match u32::from_be_bytes(head[..4].try_into().unwrap_or_default()) {
                    0 => (file_len - position, 8),
                    1 if position + 16 <= file_len => {
                        let mut large = [0_u8; 8];
                        file.read_exact(&mut large).map_err(io)?;
                        (u64::from_be_bytes(large), 16)
                    }
                    1 => (0, 16),
                    size => (u64::from(size), 8),
                };
            if size < header_len || position.saturating_add(size) > file_len {
                if moov.is_some() && &kind != b"moov" && &kind != b"moof" {
                    break;
                }
                return Err(damaged("a top-level box runs past the end of the file"));
            }
            let body_len = size - header_len;
            match &kind {
                b"ftyp" if brand.is_none() && body_len >= 4 => {
                    let mut major = [0; 4];
                    file.read_exact(&mut major).map_err(io)?;
                    brand = Some(major);
                }
                b"moov" if moov.is_none() => {
                    if body_len > MAX_MOOV_BYTES {
                        return Err(CodecError::Unsupported(
                            "the movie header is larger than 1 GiB".to_string(),
                        ));
                    }
                    let mut body = vec![0; (body_len as usize).min(MAX_MOOV_BYTES as usize)];
                    file.read_exact(&mut body).map_err(io)?;
                    moov = Some(body);
                }
                b"moof" => fragments.push_back((position, size)),
                _ => {}
            }
            position += size;
        }
        let left = file_len - position;
        if !fragments.is_empty() && left < 8 {
            let mut last = [0_u8; 8];
            file.seek(SeekFrom::Start(file_len - 8)).map_err(io)?;
            file.read_exact(&mut last).map_err(io)?;
            if last[8 - left as usize..].iter().any(|byte| *byte != 0) {
                return Err(damaged("the file ends inside the header of a box"));
            }
        }
        let moov = moov.ok_or_else(|| damaged("there is no movie header (moov)"))?;
        let container = Container::from_brand(brand).name();
        let mut demuxer = Self {
            file,
            position: u64::MAX,
            file_len,
            info: ContainerInfo {
                container: container.to_string(),
                brand: brand.map(|code| String::from_utf8_lossy(&code).trim_end().to_string()),
                ..ContainerInfo::default()
            },
            tracks: Vec::new(),
            lanes: Vec::new(),
            heads: BinaryHeap::new(),
            queued: 0,
            skipped: Vec::new(),
            fragment_samples: 0,
            by_id: HashMap::new(),
            sample_bytes: 0,
            fragments,
            guard,
            table_bytes: moov.len(),
            budget: limits.memory_bytes.unwrap_or_else(memory_share),
        };
        demuxer.parse_moov(&moov, limits)?;
        drop(moov);
        demuxer.identify_mpeg_audio()?;
        Ok(demuxer)
    }

    fn identify_mpeg_audio(&mut self) -> Result<(), CodecError> {
        let mut fragments_left = if self.queued == 0 { 2 } else { 0 };
        for index in 0..self.info.streams.len() {
            let stream = &self.info.streams[index];
            if stream.codec != Codec::Mp3 || stream.config.sample_entry != Some(*b"mp4a") {
                continue;
            }
            while self.lanes[index].is_empty() && fragments_left > 0 && self.load_fragment()? {
                fragments_left -= 1;
            }
            let Some(sample) = self.lanes[index].front().filter(|sample| sample.size >= 4) else {
                continue;
            };
            let mut header = [0; 4];
            self.file.seek(SeekFrom::Start(sample.offset)).map_err(io)?;
            self.file.get_mut().read_exact(&mut header).map_err(io)?;
            if let Some(codec) = super::super::mpeg::mpeg_audio_codec(&header) {
                self.info.streams[index].codec = codec;
            }
        }
        Ok(())
    }

    fn parse_moov(&mut self, moov: &[u8], limits: &VideoLimits) -> Result<(), CodecError> {
        let mut guard = self.guard;
        let mut held = self.working_set_bytes();
        let budget = self.budget;
        let quicktime = self.info.container == Container::Mov.name();
        let mut movie_timescale = 0_u32;
        let mut movie_duration = 0_u64;
        let mut traks = Vec::new();
        let mut trex = HashMap::new();
        let mut udta = None;
        let mut meta = None;
        children(moov, &mut guard, |kind, body, guard| {
            let mut c = Cursor::new(body);
            match &kind {
                b"mvhd" => {
                    let (version, _) = c.full_box()?;
                    c.skip(if version == 1 { 16 } else { 8 })?;
                    movie_timescale = c.u32()?;
                    movie_duration = declared_duration(&mut c, version)?;
                }
                b"trak" => {
                    held = held.saturating_add(std::mem::size_of::<Trak>());
                    if held > budget {
                        return Err(CodecError::Limit(StructureLimit::Memory {
                            bytes: held,
                            budget,
                        }));
                    }
                    let read =
                        trak(body, quicktime, limits, guard, budget - held).map_err(|error| {
                            match error {
                                CodecError::Limit(StructureLimit::Memory {
                                    bytes,
                                    budget: left,
                                }) => CodecError::Limit(StructureLimit::Memory {
                                    bytes: bytes.saturating_add(budget.saturating_sub(left)),
                                    budget,
                                }),
                                other => other,
                            }
                        })?;
                    held = budget - read.room;
                    traks.push(read);
                }
                b"mvex" => children(body, guard, |kind, body, _| {
                    if &kind == b"trex" {
                        let mut c = Cursor::new(body);
                        c.full_box()?;
                        let id = c.u32()?;
                        let description = c.u32()?;
                        let defaults = Trex {
                            description,
                            duration: c.u32()?,
                            size: c.u32()?,
                            flags: c.u32()?,
                        };
                        trex.entry(id).or_insert(defaults);
                    }
                    Ok(())
                })?,
                b"udta" => udta = Some(body),
                b"meta" => meta = Some(body),
                _ => {}
            }
            Ok(())
        })?;
        let duration = (movie_timescale > 0 && movie_duration > 0)
            .then(|| {
                rescale(
                    movie_duration as i64,
                    Timebase {
                        num: 1,
                        den: movie_timescale,
                    },
                    Timebase::MICROS,
                ) as u64
            })
            .or_else(|| {
                traks
                    .iter()
                    .filter(|t| t.timescale > 0 && t.duration > 0)
                    .map(|t| {
                        rescale(
                            t.duration as i64,
                            Timebase {
                                num: 1,
                                den: t.timescale,
                            },
                            Timebase::MICROS,
                        ) as u64
                    })
                    .max()
            });
        self.info.duration_micros = duration;
        let mut fields_budget = metadata::FieldBudget {
            held,
            limit: budget,
        };
        if let Some(body) = meta {
            self.info
                .metadata
                .extend(metadata::read_meta(body, &mut guard, &mut fields_budget)?);
        }
        if let Some(body) = udta {
            let (fields, chpl) = metadata::read_udta(body, &mut guard, &mut fields_budget)?;
            self.info.metadata.extend(fields);
            if let Some(chpl) = chpl {
                self.info.chapters = chapters(chpl, duration)?;
            }
        }
        let parsed = held.saturating_sub(self.working_set_bytes());
        self.table_bytes = fields_budget.held - parsed;
        for mut trak in traks {
            let Some(stream) = stream_info(&mut trak, movie_timescale) else {
                continue;
            };
            let index = self.info.streams.len();
            let (samples, next_dts) = if trak.skipped_tables {
                (VecDeque::new(), 0)
            } else {
                self.check_table_memory(trak.sample_count, parsed)?;
                expand(&trak, self.file_len, self.working_set_bytes())?
            };
            let settled = !samples.is_empty();
            step();
            let defaults = trex.remove(&trak.id).unwrap_or_default();
            self.by_id.entry(trak.id).or_insert(self.tracks.len());
            self.tracks.push(Track {
                stream: index,
                trex: defaults,
                mixed: trak.mixed,
                next_dts,
                decode_shift: 0,
                settled,
            });
            self.queued += samples.len();
            if let Some(sample) = samples.front() {
                self.heads.push(Reverse((sample.offset, index)));
            }
            self.lanes.push(samples);
            self.skipped.push(false);
            self.info.streams.push(stream);
        }
        self.info.declared_packets = self
            .info
            .streams
            .iter()
            .map(|s| s.declared_packets)
            .sum::<Option<u64>>()
            .filter(|_| self.fragments.is_empty());
        if !self.fragments.is_empty() {
            for stream in &mut self.info.streams {
                stream.declared_packets = None;
            }
        }
        self.info.elements = guard.elements();
        self.info.nesting_depth = guard.deepest();
        self.guard = guard;
        Ok(())
    }

    pub(in crate::video) fn skip(&mut self, stream: usize) {
        step();
        let Some(lane) = self.lanes.get_mut(stream) else {
            return;
        };
        self.skipped[stream] = true;
        self.queued -= std::mem::take(lane).len();
    }

    pub(in crate::video) fn fragment_samples(&self) -> u64 {
        self.fragment_samples
    }

    pub(in crate::video) fn holds_packet(&mut self) -> bool {
        while let Some(Reverse((_, stream))) = self.heads.peek() {
            step();
            if !self.lanes[*stream].is_empty() {
                return true;
            }
            self.heads.pop();
        }
        false
    }

    fn check_table_memory(&self, samples: u64, parsed: usize) -> Result<(), CodecError> {
        let bytes = usize::try_from(samples)
            .unwrap_or(usize::MAX)
            .saturating_mul(SAMPLE_BYTES)
            .saturating_add(parsed)
            .saturating_add(self.working_set_bytes());
        if bytes > self.budget {
            return Err(CodecError::Limit(StructureLimit::Memory {
                bytes,
                budget: self.budget,
            }));
        }
        Ok(())
    }

    pub(in crate::video) fn load_fragment(&mut self) -> Result<bool, CodecError> {
        let Some((start, size)) = self.fragments.pop_front() else {
            return Ok(false);
        };
        if size > MAX_FRAGMENT_HEADER_BYTES {
            return Err(CodecError::Unsupported(
                "a movie fragment header is larger than 64 MiB".to_string(),
            ));
        }
        self.file.seek(SeekFrom::Start(start)).map_err(io)?;
        self.position = u64::MAX;
        let held = self.working_set_bytes().saturating_add(size as usize);
        let budget = self.budget;
        if held > budget {
            return Err(CodecError::Limit(StructureLimit::Memory {
                bytes: held,
                budget,
            }));
        }
        let mut raw = vec![0; (size as usize).min(MAX_FRAGMENT_HEADER_BYTES as usize)];
        self.file.read_exact(&mut raw).map_err(io)?;
        let mut c = Cursor::new(&raw);
        let (_, len) = header(&mut c)?;
        let body = c.bytes(len)?;
        let mut guard = self.guard;
        let mut data_end = start;
        let mut first = true;
        let mut new_samples: Vec<(usize, Sample)> = Vec::new();
        let mut trafs = 0_u32;
        children(body, &mut guard, |kind, traf, guard| {
            if &kind != b"traf" {
                return Ok(());
            }
            trafs += 1;
            let mut track_id = 0;
            let mut has_header = false;
            let mut base = None;
            let mut defaults = (None, None, None);
            let mut description = None;
            let mut moof_base = false;
            let mut base_time = None;
            let mut runs = Vec::new();
            children(traf, guard, |kind, body, _| {
                let mut c = Cursor::new(body);
                match &kind {
                    b"tfhd" => {
                        has_header = true;
                        let (_, flags) = c.full_box()?;
                        track_id = c.u32()?;
                        if flags & 0x1 != 0 {
                            base = Some(c.u64()?);
                        }
                        if flags & 0x2 != 0 {
                            description = Some(c.u32()?);
                        }
                        if flags & 0x8 != 0 {
                            defaults.0 = Some(c.u32()?);
                        }
                        if flags & 0x10 != 0 {
                            defaults.1 = Some(c.u32()?);
                        }
                        if flags & 0x20 != 0 {
                            defaults.2 = Some(c.u32()?);
                        }
                        moof_base = flags & 0x2_0000 != 0;
                    }
                    b"tfdt" => {
                        let (version, _) = c.full_box()?;
                        base_time = Some(c.sized(version)?);
                    }
                    b"trun" => {
                        let bytes = held
                            .saturating_add((runs.len() + 1) * RUN_BYTES)
                            .saturating_add(new_samples.len() * FRAGMENT_SAMPLE_BYTES);
                        if bytes > budget {
                            return Err(CodecError::Limit(StructureLimit::Memory {
                                bytes,
                                budget,
                            }));
                        }
                        runs.push(body);
                    }
                    _ => {}
                }
                Ok(())
            })?;
            if !has_header {
                return Err(damaged("a track fragment has no header"));
            }
            step();
            let Some(&at) = self.by_id.get(&track_id) else {
                return Ok(());
            };
            let track = &mut self.tracks[at];
            if track.mixed && description.unwrap_or(track.trex.description) > 1 {
                return Err(CodecError::Unsupported(
                    "a track changes its sample description between movie fragments".to_string(),
                ));
            }
            let traf_base = base.unwrap_or(if moof_base || first { start } else { data_end });
            let mut offset = traf_base;
            first = false;
            if let Some(time) = base_time {
                track.next_dts = i64::try_from(time).unwrap_or(i64::MAX);
            }
            let held = held.saturating_add(runs.len() * RUN_BYTES);
            for run in runs {
                let mut c = Cursor::new(run);
                let (version, flags) = c.full_box()?;
                let count = c.u32()?;
                let per_sample = [0x100, 0x200, 0x400, 0x800]
                    .iter()
                    .filter(|bit| flags & **bit != 0)
                    .count()
                    * 4;
                if (count as usize).saturating_mul(per_sample) > c.remaining() {
                    return Err(damaged("a track run declares more samples than it holds"));
                }
                let bytes = held.saturating_add(
                    new_samples
                        .len()
                        .saturating_add(count as usize)
                        .saturating_mul(FRAGMENT_SAMPLE_BYTES),
                );
                if bytes > budget {
                    return Err(CodecError::Limit(StructureLimit::Memory { bytes, budget }));
                }
                let needed = new_samples.len() + count as usize;
                if needed > new_samples.capacity() {
                    let mut grown = reserved(needed.max(2 * new_samples.len()), held)?;
                    grown.append(&mut new_samples);
                    new_samples = grown;
                }
                if flags & 0x1 != 0 {
                    offset = traf_base
                        .checked_add_signed(i64::from(c.i32()?))
                        .ok_or_else(|| damaged("a track run starts before the file"))?;
                }
                let first_flags = if flags & 0x4 != 0 {
                    Some(c.u32()?)
                } else {
                    None
                };
                for i in 0..count {
                    let duration = if flags & 0x100 != 0 {
                        c.u32()?
                    } else {
                        defaults.0.unwrap_or(track.trex.duration)
                    };
                    let size = if flags & 0x200 != 0 {
                        c.u32()?
                    } else {
                        defaults.1.unwrap_or(track.trex.size)
                    };
                    let sample_flags = if flags & 0x400 != 0 {
                        c.u32()?
                    } else if i == 0 && first_flags.is_some() {
                        first_flags.unwrap_or(0)
                    } else {
                        defaults.2.unwrap_or(track.trex.flags)
                    };
                    let cto = if flags & 0x800 != 0 {
                        let raw = c.u32()?;
                        if version == 0 {
                            i32::try_from(raw).unwrap_or(i32::MAX)
                        } else {
                            raw as i32
                        }
                    } else {
                        0
                    };
                    let end = offset.saturating_add(u64::from(size));
                    if end > self.file_len {
                        return Err(damaged("a fragment sample lies beyond the end of the file"));
                    }
                    new_samples.push((
                        track.stream,
                        Sample {
                            offset,
                            size,
                            duration,
                            dts: track.next_dts,
                            cto: i64::from(cto),
                            sync: (sample_flags >> 16) & 1 == 0,
                        },
                    ));
                    track.next_dts = track.next_dts.saturating_add(i64::from(duration));
                    offset = end;
                }
                data_end = offset;
            }
            Ok(())
        })?;
        if trafs == 0 {
            return Err(damaged("a movie fragment holds no track fragment"));
        }
        self.guard = guard;
        self.info.elements = guard.elements();
        settle_decode_shifts(&mut self.tracks, &new_samples);
        let mut added: HashMap<usize, usize> = HashMap::new();
        for (stream, _) in &new_samples {
            if !self.skipped[*stream] {
                *added.entry(*stream).or_default() += 1;
            }
        }
        for (stream, count) in added {
            let lane = &mut self.lanes[stream];
            let mut grown = reserved(lane.len() + count, held)?;
            grown.extend(lane.drain(..));
            *lane = VecDeque::from(grown);
        }
        self.fragment_samples = self
            .fragment_samples
            .saturating_add(new_samples.len() as u64);
        for (stream, mut sample) in new_samples {
            step();
            if self.skipped[stream] {
                continue;
            }
            let shift = self.tracks[stream].decode_shift;
            sample.dts = sample.dts.saturating_add(shift);
            sample.cto = sample.cto.saturating_sub(shift);
            if self.lanes[stream].is_empty() {
                self.heads.push(Reverse((sample.offset, stream)));
            }
            let lane = &mut self.lanes[stream];
            lane.push_back(sample);
            self.queued += 1;
        }
        Ok(true)
    }
}

impl Demuxer for BmffDemuxer {
    fn info(&self) -> &ContainerInfo {
        &self.info
    }

    fn next_packet(&mut self) -> Result<Option<Packet>, CodecError> {
        loop {
            step();
            let Some(Reverse((_, stream))) = self.heads.pop() else {
                if self.load_fragment()? {
                    continue;
                }
                return Ok(None);
            };
            let Some(sample) = self.lanes[stream].pop_front() else {
                continue;
            };
            self.queued -= 1;
            if self.lanes[stream].is_empty() {
                self.lanes[stream] = VecDeque::new();
            }
            if let Some(next) = self.lanes[stream].front() {
                self.heads.push(Reverse((next.offset, stream)));
            }
            if self.position != sample.offset {
                self.file.seek(SeekFrom::Start(sample.offset)).map_err(io)?;
            }
            if sample.size as usize > MAX_PACKET_BYTES {
                return Err(CodecError::Unsupported(
                    "a sample is larger than the 128 MiB packet limit".to_string(),
                ));
            }
            self.sample_bytes = self.sample_bytes.saturating_add(u64::from(sample.size));
            if self.sample_bytes > expansion_ceiling(self.file_len, u64::MAX) {
                return Err(damaged("it asks for far more reading than its size allows"));
            }
            let mut data = vec![0; (sample.size as usize).min(MAX_PACKET_BYTES)];
            self.file.read_exact(&mut data).map_err(io)?;
            self.position = sample.offset + u64::from(sample.size);
            return Ok(Some(Packet {
                stream,
                pts: Some(sample.dts.saturating_add(sample.cto)),
                dts: Some(sample.dts),
                duration: u64::from(sample.duration),
                keyframe: sample.sync,
                data,
            }));
        }
    }

    fn working_set_bytes(&self) -> usize {
        self.table_bytes + self.queued * SAMPLE_BYTES
    }
}

#[cfg(test)]
mod tests;
