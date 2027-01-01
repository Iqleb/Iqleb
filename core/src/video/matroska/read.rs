use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use super::super::error::{CodecError, StructureLimit};
use super::super::language::parse_tag;
use super::super::limits::{StructureGuard, VideoLimits, MAX_PACKET_BYTES};
use super::super::packet::Packet;
use super::super::pipeline::Demuxer;
use super::super::stream::{
    AudioParams, Chapter, Codec, ColorRange, ContainerInfo, FrameRate, Hdr, MasteringDisplay,
    Rotation, StreamConfig, StreamDetail, StreamInfo, VideoParams,
};
use super::super::timestamp::{rescale, Timebase};
use super::codecs::codec_from_id;
use super::ebml::*;
use super::frame_samples::FrameSamples;
use crate::convert::resources::memory_share;

const MAX_HEADER_ELEMENT_BYTES: u64 = 64 << 20;
const MAX_BODY_BYTES: usize = MAX_PACKET_BYTES + (1 << 16);
const NANOS: u64 = 1_000_000_000;
const LACE_MAX: usize = 255;

#[cfg(test)]
thread_local! {
    static STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn count_steps(steps: usize) {
    STEPS.with(|total| total.set(total.get() + steps as u64));
}

struct TrackIn {
    stream: usize,
    strip: Vec<u8>,
    default_duration: u64,
    frame_samples: Option<FrameSamples>,
}

pub struct MatroskaDemuxer {
    file: BufReader<File>,
    position: u64,
    end: u64,
    info: ContainerInfo,
    tracks: Vec<TrackIn>,
    track_numbers: HashMap<u64, usize>,
    titles: Vec<String>,
    tag_names: HashSet<String>,
    scale: u64,
    cluster_time: i64,
    pending: VecDeque<Packet>,
    guard: StructureGuard,
    max_block: u64,
    budget: usize,
    held: usize,
}

fn io(error: std::io::Error) -> CodecError {
    CodecError::Io(error)
}

fn gcd(a: u64, b: u64) -> u64 {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

fn reduce(num: u64, den: u64) -> Option<(u32, u32)> {
    if num == 0 || den == 0 {
        return None;
    }
    let g = gcd(num, den);
    Some((u32::try_from(num / g).ok()?, u32::try_from(den / g).ok()?))
}

#[derive(Default)]
struct VideoIn {
    width: u32,
    height: u32,
    range: ColorRange,
    primaries: u8,
    transfer: u8,
    matrix: u8,
    light: (Option<u16>, Option<u16>),
    mastering: Option<MasteringDisplay>,
    roll: f64,
}

const HELD_COPIES: usize = 7;

fn charge(held: &mut usize, budget: usize, bytes: usize) -> Result<(), CodecError> {
    *held = held.saturating_add(bytes.saturating_mul(HELD_COPIES));
    if *held > budget {
        return Err(CodecError::Limit(StructureLimit::Memory {
            bytes: *held,
            budget,
        }));
    }
    Ok(())
}

fn colour(body: &[u8], video: &mut VideoIn, guard: &mut StructureGuard) -> Result<(), CodecError> {
    children(body, guard, |id, body, guard| {
        let code = || match body {
            [] => 2,
            _ => u8::try_from(uint(body)).unwrap_or(2),
        };
        match id {
            MATRIX_COEFFICIENTS => video.matrix = code(),
            TRANSFER_CHARACTERISTICS => video.transfer = code(),
            PRIMARIES => video.primaries = code(),
            RANGE => {
                video.range = match uint(body) {
                    1 => ColorRange::Limited,
                    2 => ColorRange::Full,
                    _ => ColorRange::Unspecified,
                }
            }
            MAX_CLL => video.light.0 = Some(uint(body).min(u64::from(u16::MAX)) as u16),
            MAX_FALL => video.light.1 = Some(uint(body).min(u64::from(u16::MAX)) as u16),
            MASTERING_METADATA => {
                let mut values = [0.0_f64; 10];
                children(body, guard, |id, body, _| {
                    if let Some(i) = CHROMATICITY.iter().position(|c| *c == id) {
                        values[i] = float(body);
                    } else if id == LUMINANCE_MAX {
                        values[8] = float(body);
                    } else if id == LUMINANCE_MIN {
                        values[9] = float(body);
                    }
                    Ok(())
                })?;
                let xy = |i: usize| {
                    (
                        (values[i] * 50_000.0).round().clamp(0.0, 65_535.0) as u16,
                        (values[i + 1] * 50_000.0).round().clamp(0.0, 65_535.0) as u16,
                    )
                };
                let lum = |v: f64| (v * 10_000.0).round().clamp(0.0, f64::from(u32::MAX)) as u32;
                video.mastering = Some(MasteringDisplay {
                    primaries: [xy(0), xy(2), xy(4)],
                    white_point: xy(6),
                    max_luminance: lum(values[8]),
                    min_luminance: lum(values[9]),
                });
            }
            _ => {}
        }
        Ok(())
    })
}

fn rotation_from_roll(roll: f64) -> Rotation {
    match (roll.round() as i64).rem_euclid(360) {
        90 => Rotation::ThreeQuarters,
        180 => Rotation::Half,
        270 => Rotation::Quarter,
        _ => Rotation::None,
    }
}

impl MatroskaDemuxer {
    pub fn open(path: &Path, limits: &VideoLimits) -> Result<Self, CodecError> {
        let file = BufReader::with_capacity(1 << 16, File::open(path).map_err(io)?);
        let file_len = file.get_ref().metadata().map_err(io)?.len();
        let mut demuxer = Self {
            file,
            position: 0,
            end: file_len,
            info: ContainerInfo::default(),
            tracks: Vec::new(),
            track_numbers: HashMap::new(),
            titles: Vec::new(),
            tag_names: HashSet::new(),
            scale: 1_000_000,
            cluster_time: 0,
            pending: VecDeque::new(),
            guard: StructureGuard::new(limits),
            max_block: limits.max_packet_bytes as u64 + (1 << 16),
            budget: limits.memory_bytes.unwrap_or_else(memory_share),
            held: 0,
        };
        let (id, size) = demuxer.header()?;
        let size = size
            .filter(|s| *s <= 4096)
            .ok_or_else(|| damaged("the EBML header"))?;
        if id != EBML {
            return Err(damaged("the file does not start with an EBML header"));
        }
        let body = demuxer.read_body(size)?;
        let mut doc_type = String::from("matroska");
        let mut guard = demuxer.guard;
        children(&body, &mut guard, |id, body, _| {
            if id == DOC_TYPE {
                doc_type = text(body);
            }
            Ok(())
        })?;
        demuxer.info.container = match doc_type.as_str() {
            "webm" => "webm".to_string(),
            "matroska" => "mkv".to_string(),
            other => {
                return Err(CodecError::Unsupported(format!(
                    "the EBML document type '{other}' is not Matroska"
                )))
            }
        };
        let (id, size) = demuxer.header()?;
        if id != SEGMENT {
            return Err(damaged("there is no Segment"));
        }
        let segment_start = demuxer.position;
        if let Some(size) = size {
            demuxer.end = segment_start + size;
        }
        guard.enter()?;
        let mut deferred = Vec::new();
        let mut seen = Vec::new();
        loop {
            if demuxer.position >= demuxer.end {
                break;
            }
            let start = demuxer.position;
            guard.element()?;
            let (id, size) = demuxer.header()?;
            if id == CLUSTER {
                demuxer.seek_to(start)?;
                break;
            }
            let size = size.ok_or_else(|| damaged("a header element has no size"))?;
            match id {
                SEEK_HEAD | INFO | TRACKS | CHAPTERS | TAGS | ATTACHMENTS => {
                    if size > MAX_HEADER_ELEMENT_BYTES {
                        return Err(CodecError::Unsupported(
                            "a Matroska header element is larger than 64 MiB".to_string(),
                        ));
                    }
                    let body = demuxer.read_body(size)?;
                    if id == SEEK_HEAD {
                        children(&body, &mut guard, |id, body, guard| {
                            if id != SEEK {
                                return Ok(());
                            }
                            let mut target = (0, 0);
                            children(body, guard, |id, body, _| {
                                match id {
                                    SEEK_ID => target.0 = uint(body) as u32,
                                    SEEK_POSITION => target.1 = uint(body),
                                    _ => {}
                                }
                                Ok(())
                            })?;
                            charge(
                                &mut demuxer.held,
                                demuxer.budget,
                                std::mem::size_of::<(u32, u64)>(),
                            )?;
                            deferred.push(target);
                            Ok(())
                        })?;
                    } else {
                        if !seen.contains(&id) {
                            seen.push(id);
                        }
                        demuxer.parse_header_element(id, &body, &mut guard)?;
                    }
                }
                _ => demuxer.skip(size)?,
            }
        }
        let first_cluster = demuxer.position;
        for (id, offset) in deferred {
            #[cfg(test)]
            count_steps(seen.len());
            if seen.contains(&id) || !matches!(id, INFO | TRACKS | CHAPTERS | TAGS | ATTACHMENTS) {
                continue;
            }
            let at = segment_start.saturating_add(offset);
            if at >= demuxer.end {
                continue;
            }
            demuxer.seek_to(at)?;
            let (found, size) = demuxer.header()?;
            let Some(size) = size.filter(|s| *s <= MAX_HEADER_ELEMENT_BYTES) else {
                continue;
            };
            if found == id {
                seen.push(id);
                let body = demuxer.read_body(size)?;
                demuxer.parse_header_element(id, &body, &mut guard)?;
            }
        }
        demuxer.seek_to(first_cluster)?;
        demuxer.place_titles();
        guard.leave();
        if demuxer.tracks.is_empty() {
            return Err(damaged("there is no track list"));
        }
        demuxer.info.elements = guard.elements();
        demuxer.info.nesting_depth = guard.deepest().max(2);
        demuxer.guard = guard;
        Ok(demuxer)
    }

    fn place_titles(&mut self) {
        #[cfg(test)]
        count_steps(self.titles.len() + self.info.metadata.len());
        let titles = std::mem::take(&mut self.titles);
        self.info.metadata.splice(
            0..0,
            titles
                .into_iter()
                .rev()
                .map(|title| ("title".to_string(), title)),
        );
        self.tag_names = HashSet::new();
    }

    fn timebase(&self) -> Timebase {
        let (num, den) = reduce(self.scale, NANOS).unwrap_or((1, 1000));
        Timebase { num, den }
    }

    fn header(&mut self) -> Result<(u32, Option<u64>), CodecError> {
        let mut raw = vec![self.byte()?];
        let id_len = vint_len(raw[0])
            .filter(|l| *l <= 4)
            .ok_or_else(|| damaged("an element ID"))?;
        for _ in 1..id_len {
            raw.push(self.byte()?);
        }
        let size_first = self.byte()?;
        let size_len = vint_len(size_first).ok_or_else(|| damaged("an element size"))?;
        raw.push(size_first);
        for _ in 1..size_len {
            raw.push(self.byte()?);
        }
        self.position += raw.len() as u64;
        let mut slice = Slice::new(&raw);
        let id = slice.id()?;
        let size = slice.size()?;
        if let Some(size) = size {
            if self.position.saturating_add(size) > self.end.max(self.position) {
                return Err(damaged("an element runs past the end of the file"));
            }
        }
        Ok((id, size))
    }

    fn byte(&mut self) -> Result<u8, CodecError> {
        let mut byte = [0_u8; 1];
        self.file.read_exact(&mut byte).map_err(io)?;
        Ok(byte[0])
    }

    fn read_body(&mut self, size: u64) -> Result<Vec<u8>, CodecError> {
        if size > MAX_BODY_BYTES as u64 {
            return Err(CodecError::Unsupported(
                "a Matroska element is larger than the packet limit".to_string(),
            ));
        }
        let mut body = vec![0; (size as usize).min(MAX_BODY_BYTES)];
        self.file.read_exact(&mut body).map_err(io)?;
        self.position += size;
        Ok(body)
    }

    fn skip(&mut self, size: u64) -> Result<(), CodecError> {
        self.seek_to(self.position.saturating_add(size))
    }

    fn seek_to(&mut self, position: u64) -> Result<(), CodecError> {
        let delta = position as i64 - self.position as i64;
        self.file.seek_relative(delta).map_err(io)?;
        self.position = position;
        Ok(())
    }

    fn parse_header_element(
        &mut self,
        id: u32,
        body: &[u8],
        guard: &mut StructureGuard,
    ) -> Result<(), CodecError> {
        match id {
            INFO => {
                let mut duration = None;
                children(body, guard, |id, body, _| {
                    match id {
                        TIMESTAMP_SCALE => self.scale = uint(body).max(1),
                        DURATION => duration = Some(float(body)),
                        TITLE => {
                            let title = text(body);
                            charge(
                                &mut self.held,
                                self.budget,
                                std::mem::size_of::<(String, String)>()
                                    + "title".len()
                                    + title.len(),
                            )?;
                            self.titles.push(title);
                        }
                        _ => {}
                    }
                    Ok(())
                })?;
                if !self.titles.is_empty() {
                    self.tag_names.insert("title".to_string());
                }
                self.info.duration_micros = duration
                    .filter(|d| d.is_finite() && *d > 0.0)
                    .map(|d| (d * self.scale as f64 / 1000.0).round() as u64);
            }
            TRACKS => {
                let mut entries = Vec::new();
                children(body, guard, |id, body, _| {
                    if id == TRACK_ENTRY {
                        charge(&mut self.held, self.budget, std::mem::size_of::<&[u8]>())?;
                        entries.push(body);
                    }
                    Ok(())
                })?;
                for entry in entries {
                    self.track_entry(entry, guard)?;
                }
            }
            CHAPTERS => {
                let mut edition = None;
                children(body, guard, |id, body, _| {
                    if id == EDITION_ENTRY && edition.is_none() {
                        edition = Some(body);
                    }
                    Ok(())
                })?;
                let mut chapters = Vec::new();
                let mut held = self.held;
                let budget = self.budget;
                if let Some(edition) = edition {
                    children(edition, guard, |id, body, guard| {
                        if id != CHAPTER_ATOM {
                            return Ok(());
                        }
                        let mut chapter = (0_u64, None, None);
                        children(body, guard, |id, body, guard| {
                            match id {
                                CHAPTER_TIME_START => chapter.0 = uint(body) / 1000,
                                CHAPTER_TIME_END => chapter.1 = Some(uint(body) / 1000),
                                CHAPTER_DISPLAY if chapter.2.is_none() => {
                                    children(body, guard, |id, body, _| {
                                        if id == CHAP_STRING && chapter.2.is_none() {
                                            chapter.2 = Some(text(body));
                                        }
                                        Ok(())
                                    })?;
                                }
                                _ => {}
                            }
                            Ok(())
                        })?;
                        charge(
                            &mut held,
                            budget,
                            std::mem::size_of::<(u64, Option<u64>, Option<String>)>()
                                + std::mem::size_of::<Chapter>()
                                + chapter.2.as_ref().map_or(0, String::len),
                        )?;
                        chapters.push(chapter);
                        Ok(())
                    })?;
                }
                self.held = held;
                let starts: Vec<u64> = chapters.iter().map(|c| c.0).collect();
                self.info.chapters = chapters
                    .into_iter()
                    .enumerate()
                    .map(|(i, (start, end, title))| Chapter {
                        start_micros: start,
                        end_micros: end
                            .or_else(|| starts.get(i + 1).copied())
                            .or(self.info.duration_micros)
                            .unwrap_or(start),
                        title,
                    })
                    .collect();
            }
            TAGS => {
                let mut fields = Vec::new();
                children(body, guard, |id, body, guard| {
                    if id != TAG {
                        return Ok(());
                    }
                    let mut global = true;
                    let mut simple = Vec::new();
                    children(body, guard, |id, body, guard| {
                        match id {
                            TARGETS => children(body, guard, |id, _, _| {
                                if matches!(id, TAG_TRACK_UID | 0x63C9 | 0x63C4 | 0x63C6) {
                                    global = false;
                                }
                                Ok(())
                            })?,
                            SIMPLE_TAG => {
                                let mut pair = (String::new(), None);
                                children(body, guard, |id, body, _| {
                                    match id {
                                        TAG_NAME => pair.0 = text(body).to_lowercase(),
                                        TAG_STRING => pair.1 = Some(text(body)),
                                        _ => {}
                                    }
                                    Ok(())
                                })?;
                                if let (false, Some(value)) = (pair.0.is_empty(), pair.1) {
                                    charge(
                                        &mut self.held,
                                        self.budget,
                                        std::mem::size_of::<(String, String)>()
                                            + std::mem::size_of::<String>()
                                            + 2 * pair.0.len()
                                            + value.len(),
                                    )?;
                                    simple.push((pair.0, value));
                                }
                            }
                            _ => {}
                        }
                        Ok(())
                    })?;
                    if global {
                        fields.extend(simple);
                    }
                    Ok(())
                })?;
                for field in fields {
                    #[cfg(test)]
                    count_steps(1);
                    if !self.tag_names.contains(&field.0) {
                        self.tag_names.insert(field.0.clone());
                        self.info.metadata.push(field);
                    }
                }
            }
            ATTACHMENTS => {
                let mut files = 0;
                children(body, guard, |id, _, _| {
                    if id == ATTACHED_FILE {
                        files += 1;
                    }
                    Ok(())
                })?;
                for _ in 0..files {
                    charge(
                        &mut self.held,
                        self.budget,
                        std::mem::size_of::<StreamInfo>(),
                    )?;
                    self.info.streams.push(StreamInfo {
                        codec: Codec::Other("attachment".to_string()),
                        timebase: Timebase { num: 1, den: 1000 },
                        bitrate_bps: None,
                        declared_packets: Some(0),
                        edit_list: Vec::new(),
                        detail: StreamDetail::Attachment,
                        config: StreamConfig::default(),
                    });
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn track_entry(&mut self, body: &[u8], guard: &mut StructureGuard) -> Result<(), CodecError> {
        let mut number = 0;
        let mut kind = 0;
        let mut codec_id = String::new();
        let mut private = Vec::new();
        let mut default_duration = 0;
        let mut legacy_language = None;
        let mut bcp47_language = None;
        let mut video = VideoIn {
            primaries: 2,
            transfer: 2,
            matrix: 2,
            ..VideoIn::default()
        };
        let mut audio = (8000.0_f64, 1_u64);
        let mut strip = Vec::new();
        let mut unsupported_encoding = false;
        let mut dolby_vision = None;
        let mut codec_delay_ns = None;
        children(body, guard, |id, body, guard| {
            match id {
                TRACK_NUMBER => number = uint(body),
                TRACK_TYPE => kind = uint(body),
                CODEC_ID => codec_id = text(body),
                CODEC_PRIVATE => private = body.to_vec(),
                DEFAULT_DURATION => default_duration = uint(body),
                CODEC_DELAY => codec_delay_ns = Some(uint(body)).filter(|ns| *ns > 0),
                LANGUAGE => legacy_language = Some(body),
                LANGUAGE_BCP47 => bcp47_language = Some(body),
                VIDEO => children(body, guard, |id, body, guard| {
                    match id {
                        PIXEL_WIDTH => video.width = u32::try_from(uint(body)).unwrap_or(u32::MAX),
                        PIXEL_HEIGHT => {
                            video.height = u32::try_from(uint(body)).unwrap_or(u32::MAX)
                        }
                        COLOUR => colour(body, &mut video, guard)?,
                        PROJECTION => children(body, guard, |id, body, _| {
                            if id == PROJECTION_POSE_ROLL {
                                video.roll = float(body);
                            }
                            Ok(())
                        })?,
                        _ => {}
                    }
                    Ok(())
                })?,
                AUDIO => children(body, guard, |id, body, _| {
                    match id {
                        SAMPLING_FREQUENCY => audio.0 = float(body),
                        CHANNELS => audio.1 = uint(body),
                        _ => {}
                    }
                    Ok(())
                })?,
                CONTENT_ENCODINGS => children(body, guard, |id, body, guard| {
                    if id != CONTENT_ENCODING {
                        return Ok(());
                    }
                    let mut compression = None;
                    let mut encryption = false;
                    children(body, guard, |id, body, guard| {
                        match id {
                            CONTENT_ENCODING_TYPE => encryption = uint(body) != 0,
                            CONTENT_COMPRESSION => {
                                let mut algo = 0;
                                let mut settings = Vec::new();
                                children(body, guard, |id, body, _| {
                                    match id {
                                        CONTENT_COMP_ALGO => algo = uint(body),
                                        CONTENT_COMP_SETTINGS => settings = body.to_vec(),
                                        _ => {}
                                    }
                                    Ok(())
                                })?;
                                compression = Some((algo, settings));
                            }
                            _ => {}
                        }
                        Ok(())
                    })?;
                    match (encryption, compression) {
                        (false, Some((3, settings))) => strip = settings,
                        _ => unsupported_encoding = true,
                    }
                    Ok(())
                })?,
                BLOCK_ADDITION_MAPPING => {
                    let mut mapping = (0, None);
                    children(body, guard, |id, body, _| {
                        match id {
                            BLOCK_ADD_ID_TYPE => mapping.0 = uint(body),
                            BLOCK_ADD_ID_EXTRA_DATA => mapping.1 = Some(body.to_vec()),
                            _ => {}
                        }
                        Ok(())
                    })?;
                    if matches!(
                        &(mapping.0 as u32).to_be_bytes(),
                        b"dvcC" | b"dvvC" | b"dvwC"
                    ) {
                        dolby_vision = mapping.1;
                    }
                }
                _ => {}
            }
            Ok(())
        })?;
        let language = if let Some(raw) = bcp47_language.or(legacy_language) {
            parse_tag(raw)
        } else {
            Some("eng".to_string())
        };
        let sample_rate = audio.0.round().clamp(0.0, f64::from(u32::MAX)) as u32;
        let channels = u16::try_from(audio.1).unwrap_or(u16::MAX);
        let (mut codec, private) = codec_from_id(&codec_id, private, sample_rate, channels);
        if unsupported_encoding {
            codec = Codec::Other(format!("{codec_id} (compressed or encrypted)"));
        }
        let detail = match kind {
            1 => {
                let frame_rate = match reduce(NANOS, default_duration) {
                    Some((num, den)) => FrameRate::Constant { num, den },
                    None => FrameRate::Variable { average: None },
                };
                StreamDetail::Video(VideoParams {
                    width: video.width,
                    height: video.height,
                    frame_rate,
                    rotation: rotation_from_roll(video.roll),
                    color_range: video.range,
                    primaries: video.primaries,
                    transfer: video.transfer,
                    matrix: video.matrix,
                    hdr: Hdr {
                        pq: video.transfer == 16,
                        hlg: video.transfer == 18,
                        mastering_display: video.mastering.is_some(),
                        content_light_level: video.light.0.is_some() || video.light.1.is_some(),
                        dolby_vision: dolby_vision.is_some(),
                    },
                })
            }
            2 => StreamDetail::Audio(AudioParams {
                sample_rate,
                channels,
            }),
            0x11 => StreamDetail::Subtitle,
            _ => StreamDetail::Data,
        };
        let light_level = (video.light.0.is_some() || video.light.1.is_some())
            .then(|| (video.light.0.unwrap_or(0), video.light.1.unwrap_or(0)));
        let timebase = self.timebase();
        let stream = self.info.streams.len();
        let frame_samples = if default_duration == 0 {
            FrameSamples::new(&codec, &private)
        } else {
            None
        };
        charge(
            &mut self.held,
            self.budget,
            std::mem::size_of::<StreamInfo>()
                + std::mem::size_of::<TrackIn>()
                + std::mem::size_of::<(u64, usize)>()
                + language.as_ref().map_or(0, String::len)
                + private.len()
                + dolby_vision.as_ref().map_or(0, Vec::len)
                + strip.len()
                + codec_id.len(),
        )?;
        self.info.streams.push(StreamInfo {
            codec,
            timebase,
            bitrate_bps: None,
            declared_packets: None,
            edit_list: Vec::new(),
            detail,
            config: StreamConfig {
                codec_private: private,
                sample_entry: None,
                language,
                mastering_display: video.mastering,
                light_level,
                dolby_vision,
                codec_delay_ns,
            },
        });
        self.track_numbers
            .entry(number)
            .or_insert(self.tracks.len());
        self.tracks.push(TrackIn {
            stream,
            strip,
            default_duration,
            frame_samples,
        });
        Ok(())
    }

    fn block(
        &mut self,
        body: &[u8],
        simple: bool,
        keyframe: bool,
        duration: Option<u64>,
    ) -> Result<(), CodecError> {
        let mut slice = Slice::new(body);
        let (number, _) = slice.vint(false)?;
        let relative = i16::from_be_bytes([slice.byte()?, slice.byte()?]);
        let flags = slice.byte()?;
        #[cfg(test)]
        count_steps(1);
        let Some(track) = self.track_numbers.get(&number).map(|at| &self.tracks[*at]) else {
            return Ok(());
        };
        let frames = lace(&mut slice, (flags >> 1) & 3)?;
        let restored = track
            .strip
            .len()
            .saturating_mul(frames.len())
            .saturating_add(body.len());
        if restored as u64 > self.max_block {
            return Err(CodecError::Unsupported(
                "a laced block grows past the packet limit once its stripped header bytes are restored"
                    .to_string(),
            ));
        }
        let timebase = self.timebase();
        let time = self.cluster_time.saturating_add(i64::from(relative));
        let per_frame = if track.default_duration > 0 {
            rescale(
                track.default_duration as i64,
                Timebase {
                    num: 1,
                    den: NANOS as u32,
                },
                timebase,
            )
            .max(0) as u64
        } else {
            duration.map_or(0, |d| d / frames.len().max(1) as u64)
        };
        let keyframe = if simple { flags & 0x80 != 0 } else { keyframe };
        let mut samples = 0;
        for (i, frame) in frames.iter().enumerate() {
            let data = [track.strip.as_slice(), frame].concat();
            let (offset, per_frame) = match &track.frame_samples {
                Some(known) => {
                    let rate = Timebase {
                        num: 1,
                        den: known.rate(),
                    };
                    let begin = rescale(samples, rate, timebase);
                    samples += i64::from(known.count(&data));
                    (begin, (rescale(samples, rate, timebase) - begin) as u64)
                }
                None => ((per_frame * i as u64) as i64, per_frame),
            };
            self.pending.push_back(Packet {
                stream: track.stream,
                pts: Some(time.saturating_add(offset)),
                dts: None,
                duration: if frames.len() == 1 {
                    duration.unwrap_or(per_frame)
                } else {
                    per_frame
                },
                keyframe,
                data,
            });
        }
        Ok(())
    }
}

fn lace<'a>(slice: &mut Slice<'a>, lacing: u8) -> Result<Vec<&'a [u8]>, CodecError> {
    if lacing == 0 {
        return Ok(vec![slice.rest()]);
    }
    let count = usize::from(slice.byte()?) + 1;
    let mut sizes = Vec::new();
    match lacing {
        1 => {
            for _ in 1..count {
                let mut size = 0_usize;
                loop {
                    let byte = slice.byte()?;
                    size += usize::from(byte);
                    if byte != 255 {
                        break;
                    }
                }
                sizes.push(size);
            }
        }
        3 => {
            let mut previous = 0_i64;
            for i in 1..count {
                let (raw, len) = slice.vint(false)?;
                let size = if i == 1 {
                    Some(raw as i64)
                } else {
                    previous.checked_add(raw as i64 - ((1_i64 << (7 * len - 1)) - 1))
                };
                let Some(size) = size.filter(|size| *size >= 0) else {
                    return Err(damaged("a laced frame has a negative size"));
                };
                sizes.push(usize::try_from(size).unwrap_or(usize::MAX));
                previous = size;
            }
        }
        _ => {
            let each = slice.remaining() / count;
            if each * count != slice.remaining() {
                return Err(damaged("a fixed lace does not divide evenly"));
            }
            sizes = vec![each; (count - 1).min(LACE_MAX)];
        }
    }
    let used = sizes
        .iter()
        .try_fold(0_usize, |total, size| total.checked_add(*size));
    if used.is_none_or(|used| used > slice.remaining()) {
        return Err(damaged("laced frames run past their block"));
    }
    let mut frames = Vec::new();
    for size in sizes {
        frames.push(slice.bytes(size)?);
    }
    frames.push(slice.rest());
    Ok(frames)
}

impl Demuxer for MatroskaDemuxer {
    fn info(&self) -> &ContainerInfo {
        &self.info
    }

    fn next_packet(&mut self) -> Result<Option<Packet>, CodecError> {
        loop {
            if let Some(packet) = self.pending.pop_front() {
                return Ok(Some(packet));
            }
            if self.position >= self.end {
                return Ok(None);
            }
            self.guard.element()?;
            let (id, size) = self.header()?;
            match (id, size) {
                (CLUSTER, _) => self.cluster_time = 0,
                (EBML, _) => return Ok(None),
                (_, None) => return Err(damaged("an element inside a cluster has no size")),
                (CLUSTER_TIMESTAMP, Some(size)) if size <= 8 => {
                    let body = self.read_body(size)?;
                    self.cluster_time = i64::try_from(uint(&body)).unwrap_or(i64::MAX);
                }
                (SIMPLE_BLOCK, Some(size)) | (BLOCK_GROUP, Some(size)) if size > self.max_block => {
                    return Err(CodecError::Unsupported(
                        "a block is larger than the packet limit".to_string(),
                    ));
                }
                (SIMPLE_BLOCK, Some(size)) => {
                    let body = self.read_body(size)?;
                    self.block(&body, true, true, None)?;
                }
                (BLOCK_GROUP, Some(size)) => {
                    let body = self.read_body(size)?;
                    let mut block = None;
                    let mut duration = None;
                    let mut keyframe = true;
                    let mut guard = self.guard;
                    children(&body, &mut guard, |id, body, _| {
                        match id {
                            BLOCK => block = Some(body),
                            BLOCK_DURATION => duration = Some(uint(body)),
                            REFERENCE_BLOCK => keyframe = false,
                            _ => {}
                        }
                        Ok(())
                    })?;
                    self.guard = guard;
                    if let Some(block) = block {
                        self.block(block, false, keyframe, duration)?;
                    }
                }
                (_, Some(size)) => self.skip(size)?,
            }
            self.info.elements = self.guard.elements();
        }
    }

    fn working_set_bytes(&self) -> usize {
        (1 << 16) + self.pending.iter().map(|p| p.data.len()).sum::<usize>()
    }
}

#[cfg(test)]
mod tests;
