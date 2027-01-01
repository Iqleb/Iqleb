use std::collections::HashMap;

use super::bits::{unescape, BitReader};
use crate::video::error::CodecError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Family {
    Avc,
    Hevc,
}

pub(super) struct Picture {
    pub offset: u64,
    pub data: Vec<u8>,
}

pub(super) fn nal_ranges(data: &[u8]) -> Vec<(usize, usize)> {
    let mut starts = Vec::new();
    let mut index = 0;
    while index + 3 <= data.len() {
        if data[index] == 0 && data[index + 1] == 0 && data[index + 2] == 1 {
            starts.push(index + 3);
            index += 3;
        } else {
            index += 1;
        }
    }
    let mut ranges = Vec::new();
    for (position, &start) in starts.iter().enumerate() {
        let mut end = starts.get(position + 1).map_or(data.len(), |next| next - 3);
        while end > start && data[end - 1] == 0 {
            end -= 1;
        }
        if end > start {
            ranges.push((start, end));
        }
    }
    ranges
}

fn nal_type(family: Family, header: u8) -> u8 {
    match family {
        Family::Avc => header & 0x1F,
        Family::Hevc => (header >> 1) & 0x3F,
    }
}

fn is_vcl(family: Family, kind: u8) -> bool {
    match family {
        Family::Avc => (1..=5).contains(&kind),
        Family::Hevc => kind <= 31,
    }
}

fn starts_picture(family: Family, kind: u8) -> bool {
    match family {
        Family::Avc => matches!(kind, 6..=9 | 14..=18),
        Family::Hevc => matches!(kind, 32..=35 | 39 | 41..=44 | 48..=55),
    }
}

fn first_slice(family: Family, data: &[u8], body: usize) -> Option<bool> {
    match family {
        Family::Avc => data.get(body + 1).map(|byte| byte & 0x80 != 0),
        Family::Hevc => data.get(body + 2).map(|byte| byte & 0x80 != 0),
    }
}

const SLICE_PROBE: usize = 24;
const MAX_PARAMETER_SETS: usize = 256;

#[derive(Clone, Copy)]
struct Framing {
    log2_max_frame_num: u32,
    frame_mbs_only: bool,
    separate_colour_plane: bool,
}

#[derive(Clone, Copy)]
struct SliceInfo {
    field: bool,
    bottom: bool,
    frame_num: u32,
}

#[derive(Clone, Copy)]
struct OpenField {
    info: SliceInfo,
    paired: bool,
}

#[derive(Default)]
pub(super) struct PictureBuffer {
    pub buffer: Vec<u8>,
    pub base: u64,
    pub scan: usize,
    pub current: Option<usize>,
    pub has_slice: bool,
    pub candidate: Option<usize>,
}

impl PictureBuffer {
    pub(super) fn end_offset(&self) -> u64 {
        self.base + self.buffer.len() as u64
    }

    pub(super) fn cut(&mut self, end: usize) -> Picture {
        let start = self.current.take().unwrap_or(0);
        let picture = Picture {
            offset: self.base + start as u64,
            data: self.buffer[start..end].to_vec(),
        };
        self.current = Some(end);
        self.has_slice = false;
        self.candidate = None;
        picture
    }

    pub(super) fn compact(&mut self) {
        let keep_from = self
            .current
            .unwrap_or_else(|| self.buffer.len().saturating_sub(4));
        if keep_from > 0 {
            self.buffer.drain(..keep_from);
            self.base += keep_from as u64;
            self.scan = self.scan.saturating_sub(keep_from);
            if let Some(current) = &mut self.current {
                *current -= keep_from;
            }
            if let Some(candidate) = &mut self.candidate {
                *candidate -= keep_from;
            }
        }
    }

    pub(super) fn clear(&mut self) {
        self.buffer.clear();
        self.current = None;
        self.has_slice = false;
        self.candidate = None;
        self.scan = 0;
    }
}

pub(super) struct PictureSplitter {
    family: Family,
    held: PictureBuffer,
    sequences: HashMap<u32, Framing>,
    pictures: HashMap<u32, u32>,
    open: Option<OpenField>,
}

impl PictureSplitter {
    pub(super) fn new(family: Family) -> Self {
        Self {
            family,
            held: PictureBuffer::default(),
            sequences: HashMap::new(),
            pictures: HashMap::new(),
            open: None,
        }
    }

    pub(super) fn buffered(&self) -> usize {
        self.held.buffer.len()
    }

    pub(super) fn end_offset(&self) -> u64 {
        self.held.end_offset()
    }

    pub(super) fn push(&mut self, data: &[u8]) -> Vec<Picture> {
        self.held.buffer.extend_from_slice(data);
        self.scan_buffer(false)
    }

    fn scan_buffer(&mut self, flush: bool) -> Vec<Picture> {
        let mut pictures = Vec::new();
        let mut index = self.held.scan;
        let limit = self.held.buffer.len();
        while index + 3 <= limit {
            if !(self.held.buffer[index] == 0
                && self.held.buffer[index + 1] == 0
                && self.held.buffer[index + 2] == 1)
            {
                index += 1;
                continue;
            }
            let body = index + 3;
            let Some(&header) = self.held.buffer.get(body) else {
                break;
            };
            let kind = nal_type(self.family, header);
            let mut start = index;
            if start > 0 && self.held.buffer[start - 1] == 0 {
                start -= 1;
            }
            if is_vcl(self.family, kind) {
                let needed = if self.family == Family::Avc {
                    SLICE_PROBE
                } else {
                    2
                };
                if !flush && self.held.buffer.len() < body + needed {
                    break;
                }
                let Some(first) = first_slice(self.family, &self.held.buffer, body) else {
                    break;
                };
                if first {
                    let joins = self.pairs_with_open_picture(start, body);
                    if self.held.has_slice && !joins {
                        let cut = self.held.candidate.unwrap_or(start);
                        pictures.push(self.held.cut(cut));
                    }
                }
                if self.held.current.is_none() {
                    self.held.current = Some(start);
                }
                self.held.has_slice = true;
                self.held.candidate = None;
            } else if starts_picture(self.family, kind) {
                if self.held.current.is_none() {
                    self.held.current = Some(start);
                }
                if self.held.has_slice && self.held.candidate.is_none() {
                    self.held.candidate = Some(start);
                }
            }
            index = body;
        }
        self.held.scan = index.max(self.held.scan);
        if !flush {
            self.held.compact();
        }
        pictures
    }

    fn pairs_with_open_picture(&mut self, start: usize, body: usize) -> bool {
        if self.family != Family::Avc {
            return false;
        }
        if let Some(current) = self.held.current {
            self.learn_parameter_sets(current, start);
        }
        let idr = self.held.buffer[body] & 0x1F == 5;
        let info = self.slice_info(body);
        let joins = match (self.open, info) {
            (Some(open), Some(info)) => {
                self.held.has_slice
                    && open.info.field
                    && !open.paired
                    && info.field
                    && info.bottom != open.info.bottom
                    && info.frame_num == open.info.frame_num
                    && !idr
            }
            _ => false,
        };
        self.open = match (joins, self.open, info) {
            (true, Some(open), _) => Some(OpenField {
                paired: true,
                ..open
            }),
            (_, _, Some(info)) => Some(OpenField {
                info,
                paired: false,
            }),
            _ => None,
        };
        joins
    }

    fn learn_parameter_sets(&mut self, from: usize, to: usize) {
        for (begin, end) in nal_ranges(&self.held.buffer[from..to]) {
            let nal = &self.held.buffer[from + begin..from + end];
            match nal[0] & 0x1F {
                7 if self.sequences.len() < MAX_PARAMETER_SETS => {
                    if let Some(sps) = parse_avc_sps(nal) {
                        self.sequences.insert(
                            sps.id,
                            Framing {
                                log2_max_frame_num: sps.log2_max_frame_num,
                                frame_mbs_only: sps.frame_mbs_only,
                                separate_colour_plane: sps.separate_colour_plane,
                            },
                        );
                    }
                }
                8 if self.pictures.len() < MAX_PARAMETER_SETS => {
                    if let Some((id, sequence)) = parse_avc_pps(nal) {
                        self.pictures.insert(id, sequence);
                    }
                }
                _ => {}
            }
        }
    }

    fn slice_info(&self, body: usize) -> Option<SliceInfo> {
        let end = self.held.buffer.len().min(body + 1 + SLICE_PROBE);
        let header = unescape(&self.held.buffer[body + 1..end]);
        let mut reader = BitReader::new(&header);
        reader.ue()?;
        reader.ue()?;
        let framing = self.sequences.get(self.pictures.get(&reader.ue()?)?)?;
        if framing.separate_colour_plane {
            reader.skip(2)?;
        }
        let frame_num = reader.bits(framing.log2_max_frame_num as usize)?;
        if framing.frame_mbs_only {
            return Some(SliceInfo {
                field: false,
                bottom: false,
                frame_num,
            });
        }
        let field = reader.bit()?;
        let bottom = field && reader.bit()?;
        Some(SliceInfo {
            field,
            bottom,
            frame_num,
        })
    }

    pub(super) fn finish(&mut self) -> Vec<Picture> {
        let mut pictures = self.scan_buffer(true);
        let end = self.held.buffer.len();
        pictures.extend(
            (self.held.has_slice && self.held.current.is_some()).then(|| self.held.cut(end)),
        );
        self.held.clear();
        self.open = None;
        pictures
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct ParameterSets {
    pub video: Vec<Vec<u8>>,
    pub sequence: Vec<Vec<u8>>,
    pub picture: Vec<Vec<u8>>,
}

const MAX_SETS: usize = 16;

impl ParameterSets {
    pub(super) fn complete(&self, family: Family) -> bool {
        !self.sequence.is_empty()
            && !self.picture.is_empty()
            && (family == Family::Avc || !self.video.is_empty())
    }

    fn slot(&mut self, family: Family, kind: u8) -> Option<&mut Vec<Vec<u8>>> {
        match (family, kind) {
            (Family::Avc, 7) | (Family::Hevc, 33) => Some(&mut self.sequence),
            (Family::Avc, 8) | (Family::Hevc, 34) => Some(&mut self.picture),
            (Family::Hevc, 32) => Some(&mut self.video),
            _ => None,
        }
    }
}

pub(super) struct Converted {
    pub data: Vec<u8>,
    pub keyframe: bool,
}

fn changed() -> CodecError {
    CodecError::Unsupported(
        "its video parameter sets change partway through the file, and Iqleb does not split or re-time a stream there".to_string(),
    )
}

pub(super) fn convert(
    family: Family,
    picture: &[u8],
    sets: &mut ParameterSets,
    frozen: bool,
) -> Result<Converted, CodecError> {
    let mut data = Vec::new();
    let mut keyframe = false;
    for (start, end) in nal_ranges(picture) {
        let nal = &picture[start..end];
        let kind = nal_type(family, nal[0]);
        if let Some(slot) = sets.slot(family, kind) {
            if !slot.iter().any(|known| known == nal) {
                if frozen || slot.len() >= MAX_SETS {
                    return Err(changed());
                }
                slot.push(nal.to_vec());
            }
            continue;
        }
        let aud = matches!((family, kind), (Family::Avc, 9) | (Family::Hevc, 35));
        if aud {
            continue;
        }
        keyframe |= match family {
            Family::Avc => kind == 5 || (kind == 6 && has_recovery_point(&nal[1..])),
            Family::Hevc => (16..=23).contains(&kind),
        };
        data.extend_from_slice(&(nal.len() as u32).to_be_bytes());
        data.extend_from_slice(nal);
    }
    Ok(Converted { data, keyframe })
}

fn has_recovery_point(sei: &[u8]) -> bool {
    let body = unescape(sei);
    let mut index = 0;
    while index + 2 <= body.len() {
        let mut kind = 0_usize;
        while *body.get(index).unwrap_or(&0) == 0xFF {
            kind += 255;
            index += 1;
        }
        let Some(&last) = body.get(index) else {
            return false;
        };
        kind += usize::from(last);
        index += 1;
        let mut size = 0_usize;
        while *body.get(index).unwrap_or(&0) == 0xFF {
            size += 255;
            index += 1;
        }
        let Some(&last) = body.get(index) else {
            return false;
        };
        size += usize::from(last);
        index += 1;
        if kind == 6 {
            return true;
        }
        index += size;
    }
    false
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Geometry {
    pub width: u32,
    pub height: u32,
    pub frame_rate: Option<(u32, u32)>,
    pub primaries: u8,
    pub transfer: u8,
    pub matrix: u8,
    pub full_range: Option<bool>,
}

pub(super) struct AvcSps {
    pub id: u32,
    pub log2_max_frame_num: u32,
    pub frame_mbs_only: bool,
    pub separate_colour_plane: bool,
    pub picture: Geometry,
    pub profile: u8,
    pub compatibility: u8,
    pub level: u8,
    pub chroma_format: u8,
    pub bit_depth_luma: u8,
    pub bit_depth_chroma: u8,
}

const HIGH_PROFILES: [u32; 12] = [100, 110, 122, 244, 44, 83, 86, 118, 128, 138, 139, 134];

fn skip_scaling_list(reader: &mut BitReader, size: usize) -> Option<()> {
    let mut last = 8_i32;
    let mut next = 8_i32;
    for _ in 0..size {
        if next != 0 {
            next = last.wrapping_add(reader.se()?).rem_euclid(256);
        }
        if next != 0 {
            last = next;
        }
    }
    Some(())
}

pub(super) fn reduce(num: u32, den: u32) -> Option<(u32, u32)> {
    if num == 0 || den == 0 {
        return None;
    }
    let (mut a, mut b) = (num, den);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    Some((num / a, den / a))
}

fn geometry(reader: &mut BitReader, hevc: bool, width: u32, height: u32) -> Geometry {
    let unspecified = Geometry {
        width,
        height,
        frame_rate: None,
        primaries: 2,
        transfer: 2,
        matrix: 2,
        full_range: None,
    };
    if reader.bit().unwrap_or(false) {
        read_vui(reader, hevc, unspecified.clone()).unwrap_or(unspecified)
    } else {
        unspecified
    }
}

fn read_vui(reader: &mut BitReader, hevc: bool, mut vui: Geometry) -> Option<Geometry> {
    if reader.bit()? && reader.bits(8)? == 255 {
        reader.skip(32)?;
    }
    if reader.bit()? {
        reader.skip(1)?;
    }
    if reader.bit()? {
        reader.skip(3)?;
        vui.full_range = Some(reader.bit()?);
        if reader.bit()? {
            vui.primaries = reader.bits(8)? as u8;
            vui.transfer = reader.bits(8)? as u8;
            vui.matrix = reader.bits(8)? as u8;
        }
    }
    if reader.bit()? {
        reader.ue()?;
        reader.ue()?;
    }
    if hevc {
        reader.skip(3)?;
        if reader.bit()? {
            for _ in 0..4 {
                reader.ue()?;
            }
        }
    }
    if reader.bit()? {
        let units = reader.bits(32)?;
        let scale = reader.bits(32)?;
        vui.frame_rate = if hevc {
            reduce(scale, units)
        } else {
            reduce(scale, units.saturating_mul(2))
        };
    }
    Some(vui)
}

pub(super) fn parse_avc_sps(nal: &[u8]) -> Option<AvcSps> {
    let body = unescape(nal.get(1..)?);
    let mut reader = BitReader::new(&body);
    let profile = reader.bits(8)?;
    let compatibility = reader.bits(8)? as u8;
    let level = reader.bits(8)? as u8;
    let id = reader.ue()?;
    let mut chroma_format = 1;
    let mut bit_depth_luma = 8;
    let mut bit_depth_chroma = 8;
    let mut separate_colour_plane = false;
    if HIGH_PROFILES.contains(&profile) {
        chroma_format = reader.ue()?;
        if chroma_format == 3 {
            separate_colour_plane = reader.bit()?;
        }
        bit_depth_luma = reader.ue()?.checked_add(8)?;
        bit_depth_chroma = reader.ue()?.checked_add(8)?;
        reader.skip(1)?;
        if reader.bit()? {
            for index in 0..(if chroma_format == 3 { 12 } else { 8 }) {
                if reader.bit()? {
                    skip_scaling_list(&mut reader, if index < 6 { 16 } else { 64 })?;
                }
            }
        }
    }
    let log2_max_frame_num = reader.ue()?.checked_add(4)?;
    if log2_max_frame_num > 16 {
        return None;
    }
    match reader.ue()? {
        0 => {
            reader.ue()?;
        }
        1 => {
            reader.skip(1)?;
            reader.se()?;
            reader.se()?;
            for _ in 0..reader.ue()?.min(255) {
                reader.se()?;
            }
        }
        _ => {}
    }
    reader.ue()?;
    reader.skip(1)?;
    let width_mbs = reader.ue()?.checked_add(1)?;
    let height_units = reader.ue()?.checked_add(1)?;
    let frame_only = reader.bit()?;
    if !frame_only {
        reader.skip(1)?;
    }
    reader.skip(1)?;
    let (mut left, mut right, mut top, mut bottom) = (0, 0, 0, 0);
    if reader.bit()? {
        left = reader.ue()?;
        right = reader.ue()?;
        top = reader.ue()?;
        bottom = reader.ue()?;
    }
    let (unit_x, unit_y): (u32, u32) = match chroma_format {
        0 | 3 => (1, 1),
        2 => (2, 1),
        _ => (2, 2),
    };
    let unit_y = unit_y * if frame_only { 1 } else { 2 };
    if chroma_format > 3
        || !(8..=14).contains(&bit_depth_luma)
        || !(8..=14).contains(&bit_depth_chroma)
    {
        return None;
    }
    let width = width_mbs
        .checked_mul(16)?
        .checked_sub(unit_x.checked_mul(left.checked_add(right)?)?)?;
    let height = height_units
        .checked_mul(16 * if frame_only { 1 } else { 2 })?
        .checked_sub(unit_y.checked_mul(top.checked_add(bottom)?)?)?;
    if width == 0 || height == 0 {
        return None;
    }
    Some(AvcSps {
        id,
        log2_max_frame_num,
        frame_mbs_only: frame_only,
        separate_colour_plane,
        picture: geometry(&mut reader, false, width, height),
        profile: profile as u8,
        compatibility,
        level,
        chroma_format: chroma_format as u8,
        bit_depth_luma: bit_depth_luma as u8,
        bit_depth_chroma: bit_depth_chroma as u8,
    })
}

pub(super) fn parse_avc_pps(nal: &[u8]) -> Option<(u32, u32)> {
    let body = unescape(nal.get(1..)?);
    let mut reader = BitReader::new(&body);
    Some((reader.ue()?, reader.ue()?))
}

pub(super) fn avcc(sets: &ParameterSets, sps: &AvcSps) -> Vec<u8> {
    let mut out = vec![
        1,
        sps.profile,
        sps.compatibility,
        sps.level,
        0xFF,
        0xE0 | sets.sequence.len() as u8,
    ];
    for set in &sets.sequence {
        out.extend_from_slice(&(set.len() as u16).to_be_bytes());
        out.extend_from_slice(set);
    }
    out.push(sets.picture.len() as u8);
    for set in &sets.picture {
        out.extend_from_slice(&(set.len() as u16).to_be_bytes());
        out.extend_from_slice(set);
    }
    if HIGH_PROFILES.contains(&u32::from(sps.profile)) {
        out.push(0xFC | sps.chroma_format);
        out.push(0xF8 | (sps.bit_depth_luma - 8));
        out.push(0xF8 | (sps.bit_depth_chroma - 8));
        out.push(0);
    }
    out
}

pub(super) struct HevcSps {
    pub picture: Geometry,
    pub profile_byte: u8,
    pub compatibility: [u8; 4],
    pub constraints: [u8; 6],
    pub level: u8,
    pub chroma_format: u8,
    pub bit_depth_luma: u8,
    pub bit_depth_chroma: u8,
    pub temporal_layers: u8,
    pub nested: bool,
}

struct RefSet {
    negative: Vec<i32>,
    positive: Vec<i32>,
}

fn picture_distance(reader: &mut BitReader) -> Option<i32> {
    Some(i32::from(u16::try_from(reader.ue()?).ok()?) + 1)
}

fn short_term_set(
    reader: &mut BitReader,
    index: usize,
    count: usize,
    sets: &[RefSet],
) -> Option<RefSet> {
    let inter = index != 0 && reader.bit()?;
    if !inter {
        let negatives = reader.ue()?;
        let positives = reader.ue()?;
        if negatives > 16 || positives > 16 {
            return None;
        }
        let mut point = 0_i32;
        let mut negative = Vec::new();
        for _ in 0..negatives {
            point -= picture_distance(reader)?;
            reader.skip(1)?;
            negative.push(point);
        }
        point = 0;
        let mut positive = Vec::new();
        for _ in 0..positives {
            point += picture_distance(reader)?;
            reader.skip(1)?;
            positive.push(point);
        }
        return Some(RefSet { negative, positive });
    }
    let delta_index = if index == count {
        reader.ue()? as usize
    } else {
        0
    };
    let sign = reader.bit()?;
    let magnitude = picture_distance(reader)?;
    let delta = if sign { -magnitude } else { magnitude };
    let reference = sets.get(index.checked_sub(delta_index.checked_add(1)?)?)?;
    let total = reference.negative.len() + reference.positive.len();
    let mut keep = Vec::new();
    for _ in 0..=total {
        let used = reader.bit()?;
        keep.push(used || reader.bit()?);
    }
    let (keep_negative, rest) = keep.split_at(reference.negative.len());
    let (keep_positive, keep_delta) = rest.split_at(reference.positive.len());
    let keep_delta = keep_delta[0];
    let kept = |points: &[i32], flags: &[bool], wanted: fn(i32) -> bool| -> Vec<i32> {
        points
            .iter()
            .zip(flags)
            .map(|(point, keep)| (point + delta, *keep))
            .filter(|(point, keep)| *keep && wanted(*point))
            .map(|(point, _)| point)
            .collect()
    };
    let before = |point: i32| point < 0;
    let after = |point: i32| point > 0;
    let mut negative: Vec<i32> = {
        let mut points = kept(&reference.positive, keep_positive, before);
        points.reverse();
        points
    };
    if delta < 0 && keep_delta {
        negative.push(delta);
    }
    negative.extend(kept(&reference.negative, keep_negative, before));
    let mut positive: Vec<i32> = {
        let mut points = kept(&reference.negative, keep_negative, after);
        points.reverse();
        points
    };
    if delta > 0 && keep_delta {
        positive.push(delta);
    }
    positive.extend(kept(&reference.positive, keep_positive, after));
    Some(RefSet { negative, positive })
}

pub(super) fn parse_hevc_sps(nal: &[u8]) -> Option<HevcSps> {
    let body = unescape(nal.get(2..)?);
    let mut reader = BitReader::new(&body);
    reader.skip(4)?;
    let sub_layers = reader.bits(3)? as usize;
    let nested = reader.bit()?;
    let profile_byte = reader.bits(8)? as u8;
    let compatibility = reader.bits(32)?.to_be_bytes();
    let high = reader.bits(16)?;
    let low = reader.bits(32)?;
    let mut constraints = [0_u8; 6];
    constraints[..2].copy_from_slice(&(high as u16).to_be_bytes());
    constraints[2..].copy_from_slice(&low.to_be_bytes());
    let level = reader.bits(8)? as u8;
    let mut profile_present = [false; 8];
    let mut level_present = [false; 8];
    for index in 0..sub_layers {
        profile_present[index] = reader.bit()?;
        level_present[index] = reader.bit()?;
    }
    if sub_layers > 0 {
        reader.skip(2 * (8 - sub_layers))?;
    }
    for index in 0..sub_layers {
        if profile_present[index] {
            reader.skip(88)?;
        }
        if level_present[index] {
            reader.skip(8)?;
        }
    }
    reader.ue()?;
    let chroma_format = reader.ue()?;
    if chroma_format > 3 {
        return None;
    }
    if chroma_format == 3 {
        reader.skip(1)?;
    }
    let width = reader.ue()?;
    let height = reader.ue()?;
    let (mut left, mut right, mut top, mut bottom) = (0, 0, 0, 0);
    if reader.bit()? {
        left = reader.ue()?;
        right = reader.ue()?;
        top = reader.ue()?;
        bottom = reader.ue()?;
    }
    let unit_x: u32 = if chroma_format == 1 || chroma_format == 2 {
        2
    } else {
        1
    };
    let unit_y: u32 = if chroma_format == 1 { 2 } else { 1 };
    let width = width.checked_sub(unit_x.checked_mul(left.checked_add(right)?)?)?;
    let height = height.checked_sub(unit_y.checked_mul(top.checked_add(bottom)?)?)?;
    let bit_depth_luma = reader.ue()?.checked_add(8)?;
    let bit_depth_chroma = reader.ue()?.checked_add(8)?;
    if width == 0
        || height == 0
        || !(8..=16).contains(&bit_depth_luma)
        || !(8..=16).contains(&bit_depth_chroma)
    {
        return None;
    }
    let poc_bits = reader.ue()?.checked_add(4)? as usize;
    let ordering_all = reader.bit()?;
    for _ in (if ordering_all { 0 } else { sub_layers })..=sub_layers {
        reader.ue()?;
        reader.ue()?;
        reader.ue()?;
    }
    for _ in 0..6 {
        reader.ue()?;
    }
    if reader.bit()? && reader.bit()? {
        for size in 0..4_usize {
            let step = if size == 3 { 3 } else { 1 };
            let mut matrix = 0;
            while matrix < 6 {
                if !reader.bit()? {
                    reader.ue()?;
                } else {
                    let coefficients = 64.min(1_usize << (4 + (size << 1)));
                    if size > 1 {
                        reader.se()?;
                    }
                    for _ in 0..coefficients {
                        reader.se()?;
                    }
                }
                matrix += step;
            }
        }
    }
    reader.skip(2)?;
    if reader.bit()? {
        reader.skip(8)?;
        reader.ue()?;
        reader.ue()?;
        reader.skip(1)?;
    }
    let count = reader.ue()? as usize;
    if count > 64 {
        return None;
    }
    let mut sets: Vec<RefSet> = Vec::new();
    for index in 0..count {
        let set = short_term_set(&mut reader, index, count, &sets)?;
        sets.push(set);
    }
    if reader.bit()? {
        for _ in 0..reader.ue()?.min(32) {
            reader.skip(poc_bits + 1)?;
        }
    }
    reader.skip(2)?;
    Some(HevcSps {
        picture: geometry(&mut reader, true, width, height),
        profile_byte,
        compatibility,
        constraints,
        level,
        chroma_format: chroma_format as u8,
        bit_depth_luma: bit_depth_luma as u8,
        bit_depth_chroma: bit_depth_chroma as u8,
        temporal_layers: (sub_layers + 1) as u8,
        nested,
    })
}

pub(super) fn hvcc(sets: &ParameterSets, sps: &HevcSps) -> Vec<u8> {
    let mut out = vec![1, sps.profile_byte];
    out.extend_from_slice(&sps.compatibility);
    out.extend_from_slice(&sps.constraints);
    out.push(sps.level);
    out.extend_from_slice(&[0xF0, 0x00, 0xFC]);
    out.push(0xFC | sps.chroma_format);
    out.push(0xF8 | (sps.bit_depth_luma - 8));
    out.push(0xF8 | (sps.bit_depth_chroma - 8));
    out.extend_from_slice(&[0, 0]);
    out.push((sps.temporal_layers << 3) | (u8::from(sps.nested) << 2) | 3);
    out.push(3);
    for (kind, group) in [
        (32_u8, &sets.video),
        (33, &sets.sequence),
        (34, &sets.picture),
    ] {
        out.push(0x80 | kind);
        out.extend_from_slice(&(group.len() as u16).to_be_bytes());
        for set in group {
            out.extend_from_slice(&(set.len() as u16).to_be_bytes());
            out.extend_from_slice(set);
        }
    }
    out
}
