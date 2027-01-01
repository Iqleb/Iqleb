use std::collections::VecDeque;

use super::annexb::{self, Family, Geometry, ParameterSets, PictureSplitter};
use super::audio::{self, Ac3Info, AdtsInfo, Latm, LatmOutcome, MpaInfo};
use super::clock::Unwrap;
use super::frames::{FrameSplitter, RawFrame};
use super::mpeg2::{self, Mpeg2Splitter};
use crate::video::error::CodecError;
use crate::video::notes::Damage;
use crate::video::packet::Packet;
use crate::video::stream::{
    AudioParams, Codec, ColorRange, FrameRate, Hdr, Rotation, StreamConfig, StreamDetail,
    StreamInfo, StreamKind, VideoParams,
};
use crate::video::timestamp::{rescale, Timebase};

pub(super) const TICKS: Timebase = Timebase {
    num: 1,
    den: 90_000,
};
const JUMP_SECONDS: i64 = 10;
const MAX_MARKERS: usize = 4096;
const RATE_SAMPLES: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EsKind {
    Avc,
    Hevc,
    Mpeg2Video,
    AacAdts,
    AacLatm,
    Ac3,
    MpegAudio,
}

impl EsKind {
    pub(super) fn is_video(self) -> bool {
        matches!(self, Self::Avc | Self::Hevc | Self::Mpeg2Video)
    }
}

pub(super) struct Pes {
    pub pts: Option<u64>,
    pub dts: Option<u64>,
    pub data: Vec<u8>,
    pub random_access: bool,
}

struct Marker {
    offset: u64,
    pts: Option<i64>,
    dts: Option<i64>,
    random_access: bool,
}

enum VideoSplitter {
    Nal(PictureSplitter),
    Mpeg2(Mpeg2Splitter),
}

enum AudioFrames {
    Adts(FrameSplitter<AdtsInfo>),
    Loas(FrameSplitter<()>, Latm),
    Ac3(FrameSplitter<Ac3Info>),
    Mpa(FrameSplitter<MpaInfo>),
}

struct VideoSetup {
    codec: Codec,
    geometry: Geometry,
    private: Vec<u8>,
}

struct AudioSetup {
    codec: Codec,
    rate: u32,
    channels: u16,
    private: Vec<u8>,
}

enum Body {
    Video {
        splitter: VideoSplitter,
        sets: ParameterSets,
        setup: Option<VideoSetup>,
    },
    Audio {
        frames: AudioFrames,
        setup: Option<AudioSetup>,
        next: Option<i64>,
    },
    Skipped(StreamKind, String),
}

pub(super) struct Track {
    pub index: usize,
    kind: Option<EsKind>,
    language: Option<String>,
    unwrap: Unwrap,
    markers: VecDeque<Marker>,
    body: Body,
    shift: i64,
    last_dts: Option<i64>,
    epoch: Option<i64>,
    max_reference: i64,
    frame_ticks: Option<i64>,
    deltas: Vec<i64>,
    seen_key: bool,
    frozen: bool,
    first_decode: Option<i64>,
    pub packets: u64,
}

fn unsupported(text: &str) -> CodecError {
    CodecError::Unsupported(text.to_string())
}

fn color_range(full: Option<bool>) -> ColorRange {
    match full {
        Some(true) => ColorRange::Full,
        Some(false) => ColorRange::Limited,
        None => ColorRange::Unspecified,
    }
}

impl Track {
    pub(super) fn new(index: usize, kind: EsKind, language: Option<String>) -> Self {
        let body = match kind {
            EsKind::Avc | EsKind::Hevc => Body::Video {
                splitter: VideoSplitter::Nal(PictureSplitter::new(if kind == EsKind::Avc {
                    Family::Avc
                } else {
                    Family::Hevc
                })),
                sets: ParameterSets::default(),
                setup: None,
            },
            EsKind::Mpeg2Video => Body::Video {
                splitter: VideoSplitter::Mpeg2(Mpeg2Splitter::new()),
                sets: ParameterSets::default(),
                setup: None,
            },
            EsKind::AacAdts => Body::Audio {
                frames: AudioFrames::Adts(FrameSplitter::new(audio::adts)),
                setup: None,
                next: None,
            },
            EsKind::AacLatm => Body::Audio {
                frames: AudioFrames::Loas(FrameSplitter::new(audio::loas), Latm::default()),
                setup: None,
                next: None,
            },
            EsKind::Ac3 => Body::Audio {
                frames: AudioFrames::Ac3(FrameSplitter::new(audio::ac3)),
                setup: None,
                next: None,
            },
            EsKind::MpegAudio => Body::Audio {
                frames: AudioFrames::Mpa(FrameSplitter::new(audio::mpeg_audio)),
                setup: None,
                next: None,
            },
        };
        Self::with_body(index, Some(kind), language, body)
    }

    pub(super) fn skipped(
        index: usize,
        kind: StreamKind,
        name: String,
        language: Option<String>,
    ) -> Self {
        Self::with_body(index, None, language, Body::Skipped(kind, name))
    }

    fn with_body(index: usize, kind: Option<EsKind>, language: Option<String>, body: Body) -> Self {
        Self {
            index,
            kind,
            language,
            unwrap: Unwrap::new(),
            markers: VecDeque::new(),
            body,
            shift: 0,
            last_dts: None,
            epoch: None,
            max_reference: -1,
            frame_ticks: None,
            deltas: Vec::new(),
            seen_key: false,
            frozen: false,
            first_decode: None,
            packets: 0,
        }
    }

    pub(super) fn is_skipped(&self) -> bool {
        matches!(self.body, Body::Skipped(..))
    }

    pub(super) fn is_video(&self) -> bool {
        self.kind.is_some_and(EsKind::is_video)
    }

    pub(super) fn is_audio(&self) -> bool {
        self.kind.is_some_and(|kind| !kind.is_video())
    }

    pub(super) fn ready(&self) -> bool {
        match &self.body {
            Body::Video { setup, .. } => setup.is_some(),
            Body::Audio { setup, .. } => setup.is_some(),
            Body::Skipped(..) => true,
        }
    }

    pub(super) fn freeze(&mut self) {
        self.frozen = true;
    }

    pub(super) fn first_decode(&self) -> Option<i64> {
        self.first_decode
    }

    pub(super) fn buffered(&self) -> usize {
        match &self.body {
            Body::Video { splitter, .. } => match splitter {
                VideoSplitter::Nal(splitter) => splitter.buffered(),
                VideoSplitter::Mpeg2(splitter) => splitter.buffered(),
            },
            Body::Audio { frames, .. } => match frames {
                AudioFrames::Adts(splitter) => splitter.buffered(),
                AudioFrames::Loas(splitter, _) => splitter.buffered(),
                AudioFrames::Ac3(splitter) => splitter.buffered(),
                AudioFrames::Mpa(splitter) => splitter.buffered(),
            },
            Body::Skipped(..) => 0,
        }
    }

    fn end_offset(&self) -> u64 {
        match &self.body {
            Body::Video { splitter, .. } => match splitter {
                VideoSplitter::Nal(splitter) => splitter.end_offset(),
                VideoSplitter::Mpeg2(splitter) => splitter.end_offset(),
            },
            Body::Audio { frames, .. } => match frames {
                AudioFrames::Adts(splitter) => splitter.end_offset(),
                AudioFrames::Loas(splitter, _) => splitter.end_offset(),
                AudioFrames::Ac3(splitter) => splitter.end_offset(),
                AudioFrames::Mpa(splitter) => splitter.end_offset(),
            },
            Body::Skipped(..) => 0,
        }
    }

    fn take_marker(&mut self, offset: u64) -> Option<Marker> {
        let mut taken = None;
        while self
            .markers
            .front()
            .is_some_and(|marker| marker.offset <= offset)
        {
            taken = self.markers.pop_front();
        }
        taken
    }

    pub(super) fn mark(&mut self, pes: &Pes) {
        let offset = self.end_offset();
        let pts = pes.pts.map(|raw| self.unwrap.apply(raw));
        let dts = pes.dts.map(|raw| self.unwrap.apply(raw));
        self.markers.push_back(Marker {
            offset,
            pts,
            dts,
            random_access: pes.random_access,
        });
        if self.markers.len() > MAX_MARKERS {
            self.markers.pop_front();
        }
    }

    pub(super) fn feed(
        &mut self,
        piece: &[u8],
        damage: &mut Damage,
        out: &mut VecDeque<Packet>,
    ) -> Result<(), CodecError> {
        self.consume(Some(piece), damage, out)
    }

    pub(super) fn finish(
        &mut self,
        damage: &mut Damage,
        out: &mut VecDeque<Packet>,
    ) -> Result<(), CodecError> {
        self.consume(None, damage, out)
    }

    fn consume(
        &mut self,
        data: Option<&[u8]>,
        damage: &mut Damage,
        out: &mut VecDeque<Packet>,
    ) -> Result<(), CodecError> {
        let flush = data.is_none();
        let bytes = data.unwrap_or(&[]);
        match &mut self.body {
            Body::Video { splitter, .. } => {
                let pictures = match splitter {
                    VideoSplitter::Nal(splitter) => {
                        if flush {
                            splitter.finish()
                        } else {
                            splitter.push(bytes)
                        }
                    }
                    VideoSplitter::Mpeg2(splitter) => {
                        let mut pictures = splitter.push(bytes);
                        pictures.extend(if flush { splitter.finish() } else { None });
                        pictures
                    }
                };
                for picture in pictures {
                    self.video_picture(picture, damage, out)?;
                }
                Ok(())
            }
            Body::Audio { frames, .. } => {
                match frames {
                    AudioFrames::Adts(splitter) => {
                        let split = splitter.push(bytes, flush);
                        damage.bad_packets += u64::from(split.skipped > 0);
                        for frame in split.frames {
                            self.adts_frame(frame, damage, out)?;
                        }
                    }
                    AudioFrames::Loas(splitter, _) => {
                        let split = splitter.push(bytes, flush);
                        damage.bad_packets += u64::from(split.skipped > 0);
                        for frame in split.frames {
                            self.loas_frame(frame, damage, out)?;
                        }
                    }
                    AudioFrames::Ac3(splitter) => {
                        let split = splitter.push(bytes, flush);
                        damage.bad_packets += u64::from(split.skipped > 0);
                        for frame in split.frames {
                            self.ac3_frame(frame, damage, out)?;
                        }
                    }
                    AudioFrames::Mpa(splitter) => {
                        let split = splitter.push(bytes, flush);
                        damage.bad_packets += u64::from(split.skipped > 0);
                        for frame in split.frames {
                            self.mpa_frame(frame, damage, out)?;
                        }
                    }
                }
                Ok(())
            }
            Body::Skipped(..) => Ok(()),
        }
    }

    fn video_picture(
        &mut self,
        picture: annexb::Picture,
        damage: &mut Damage,
        out: &mut VecDeque<Packet>,
    ) -> Result<(), CodecError> {
        let frozen = self.frozen;
        let kind = self.kind;
        let marker = self.take_marker(picture.offset);
        let Body::Video { sets, setup, .. } = &mut self.body else {
            return Ok(());
        };
        let mut keyframe;
        let mut reference = None;
        let data = match kind {
            Some(EsKind::Avc) | Some(EsKind::Hevc) => {
                let family = if kind == Some(EsKind::Avc) {
                    Family::Avc
                } else {
                    Family::Hevc
                };
                let converted = annexb::convert(family, &picture.data, sets, frozen)?;
                keyframe = converted.keyframe;
                if setup.is_none() && sets.complete(family) {
                    *setup = build_nal_setup(family, sets);
                    if setup.is_none() {
                        return Err(unsupported("its video parameter sets cannot be read"));
                    }
                }
                converted.data
            }
            _ => {
                let info = mpeg2::first_picture(&picture.data);
                keyframe = info.as_ref().is_some_and(|info| info.keyframe);
                reference = info.map(|info| Mpeg2Picture {
                    reference: i64::from(info.temporal_reference),
                    bidirectional: info.bidirectional,
                    new_group: has_group_header(&picture.data),
                });
                if setup.is_none() {
                    if let Some(sequence) = mpeg2::sequence(&picture.data) {
                        *setup = Some(mpeg2_setup(sequence));
                    }
                }
                picture.data
            }
        };
        keyframe |= marker.as_ref().is_some_and(|marker| marker.random_access)
            && kind != Some(EsKind::Mpeg2Video);
        if data.is_empty() {
            return Ok(());
        }
        if !self.seen_key {
            if !keyframe {
                damage.leading_frames += 1;
                return Ok(());
            }
            self.seen_key = true;
        }
        if self.frame_ticks.is_none() {
            if let Body::Video {
                setup: Some(setup), ..
            } = &self.body
            {
                if let Some((num, den)) = setup.geometry.frame_rate {
                    self.frame_ticks = Some(rescale(
                        i64::from(den),
                        Timebase { num: 1, den: num },
                        TICKS,
                    ));
                }
            }
        }
        let Some((pts, dts)) = self.video_time(marker, reference, damage) else {
            damage.bad_packets += 1;
            return Ok(());
        };
        let duration = self.frame_ticks.unwrap_or(0).max(0) as u64;
        if self.first_decode.is_none() {
            self.first_decode = Some(dts);
        }
        self.packets += 1;
        out.push_back(Packet {
            stream: self.index,
            pts: Some(pts),
            dts: Some(dts),
            duration,
            keyframe,
            data,
        });
        Ok(())
    }

    fn video_time(
        &mut self,
        marker: Option<Marker>,
        picture: Option<Mpeg2Picture>,
        damage: &mut Damage,
    ) -> Option<(i64, i64)> {
        let explicit = marker.and_then(|marker| {
            let pts = marker.pts.or(marker.dts)?;
            Some((pts, marker.dts.unwrap_or(pts)))
        });
        let step = self.frame_ticks.unwrap_or(0);
        let (pts, dts) = match explicit {
            Some((pts, dts)) => {
                let mut pts = pts + self.shift;
                let mut dts = dts + self.shift;
                if let Some(last) = self.last_dts {
                    let delta = dts - last;
                    if !(0..=JUMP_SECONDS * 90_000).contains(&delta) {
                        let fix = last + step - dts;
                        self.shift += fix;
                        pts += fix;
                        dts += fix;
                        damage.discontinuities += 1;
                    }
                }
                if let Some(picture) = &picture {
                    self.epoch = Some(pts - picture.reference * step);
                    self.max_reference = if picture.new_group {
                        picture.reference
                    } else {
                        self.max_reference.max(picture.reference)
                    };
                }
                (pts.max(dts), dts)
            }
            None => {
                let last = self.last_dts?;
                let (pts, bidirectional) = match &picture {
                    Some(picture) => {
                        let mut epoch = self.epoch?;
                        if picture.new_group {
                            epoch += (self.max_reference + 1) * step;
                            self.max_reference = picture.reference;
                        } else {
                            self.max_reference = self.max_reference.max(picture.reference);
                        }
                        self.epoch = Some(epoch);
                        (epoch + picture.reference * step, picture.bidirectional)
                    }
                    None => (last + step, false),
                };
                let dts = if bidirectional { pts } else { last + step };
                (pts.max(dts), dts)
            }
        };
        if let Some(last) = self.last_dts {
            if dts > last && self.deltas.len() < RATE_SAMPLES {
                self.deltas.push(dts - last);
            }
        }
        if self.frame_ticks.is_none() && self.deltas.len() >= 8 {
            self.frame_ticks = self.deltas.iter().min().copied();
        }
        self.last_dts = Some(dts);
        Some((pts, dts))
    }

    fn audio_time(
        &mut self,
        offset: u64,
        samples: u32,
        rate: u32,
        damage: &mut Damage,
    ) -> Option<i64> {
        let marker = self.take_marker(offset);
        let timebase = Timebase { num: 1, den: rate };
        let actual = marker
            .and_then(|marker| marker.pts.or(marker.dts))
            .map(|time| rescale(time + self.shift, TICKS, timebase));
        let frame = i64::from(samples);
        let Body::Audio { next, .. } = &mut self.body else {
            return None;
        };
        let position = match (*next, actual) {
            (None, None) => return None,
            (None, Some(actual)) => actual,
            (Some(expected), None) => expected,
            (Some(expected), Some(actual)) => {
                let difference = actual - expected;
                if difference.abs() < frame {
                    expected
                } else if difference > 0 && difference <= JUMP_SECONDS * i64::from(rate) {
                    damage.discontinuities += 1;
                    actual
                } else {
                    self.shift += rescale(expected - actual, timebase, TICKS);
                    damage.discontinuities += 1;
                    expected
                }
            }
        };
        *next = Some(position + frame);
        Some(position)
    }

    fn emit_audio(
        &mut self,
        position: i64,
        samples: u32,
        rate: u32,
        data: Vec<u8>,
        out: &mut VecDeque<Packet>,
    ) {
        if self.first_decode.is_none() {
            self.first_decode = Some(rescale(position, Timebase { num: 1, den: rate }, TICKS));
        }
        self.packets += 1;
        out.push_back(Packet {
            stream: self.index,
            pts: Some(position),
            dts: Some(position),
            duration: u64::from(samples),
            keyframe: true,
            data,
        });
    }

    fn set_audio(&mut self, setup: AudioSetup) -> Result<(), CodecError> {
        let Body::Audio { setup: current, .. } = &mut self.body else {
            return Ok(());
        };
        match current {
            None => {
                *current = Some(setup);
                Ok(())
            }
            Some(known)
                if known.codec == setup.codec
                    && known.rate == setup.rate
                    && known.channels == setup.channels =>
            {
                Ok(())
            }
            Some(_) => Err(unsupported(
                "an audio stream changes its format partway through the file, and Iqleb does not split or re-time a stream there",
            )),
        }
    }

    fn adts_frame(
        &mut self,
        frame: RawFrame<AdtsInfo>,
        damage: &mut Damage,
        out: &mut VecDeque<Packet>,
    ) -> Result<(), CodecError> {
        let info = frame.info;
        if info.blocks != 0 {
            return Err(unsupported(
                "an AAC frame holds more than one raw data block",
            ));
        }
        let Some(channels) = audio::channels_for(info.channel_config) else {
            return Err(unsupported(
                "an AAC stream has no fixed channel configuration",
            ));
        };
        let rate = audio::AAC_RATES[usize::from(info.rate_index)];
        self.set_audio(AudioSetup {
            codec: Codec::Aac,
            rate,
            channels,
            private: audio::asc_from_adts(&info),
        })?;
        if let Some(position) = self.audio_time(frame.offset, 1024, rate, damage) {
            self.emit_audio(
                position,
                1024,
                rate,
                frame.data[info.header..].to_vec(),
                out,
            );
        }
        Ok(())
    }

    fn loas_frame(
        &mut self,
        frame: RawFrame<()>,
        damage: &mut Damage,
        out: &mut VecDeque<Packet>,
    ) -> Result<(), CodecError> {
        let Body::Audio {
            frames: AudioFrames::Loas(_, latm),
            ..
        } = &mut self.body
        else {
            return Ok(());
        };
        let payload = match latm.frame(&frame.data) {
            LatmOutcome::Frame(payload) => payload,
            LatmOutcome::Skip => {
                damage.bad_packets += 1;
                return Ok(());
            }
            LatmOutcome::Unsupported => {
                return Err(unsupported(
                    "an AAC LATM stream uses a configuration Iqleb cannot read",
                ))
            }
        };
        let Some(config) = latm.config.clone() else {
            return Ok(());
        };
        self.set_audio(AudioSetup {
            codec: Codec::Aac,
            rate: config.rate,
            channels: config.channels,
            private: config.bytes,
        })?;
        if let Some(position) = self.audio_time(frame.offset, 1024, config.rate, damage) {
            self.emit_audio(position, 1024, config.rate, payload, out);
        }
        Ok(())
    }

    fn ac3_frame(
        &mut self,
        frame: RawFrame<Ac3Info>,
        damage: &mut Damage,
        out: &mut VecDeque<Packet>,
    ) -> Result<(), CodecError> {
        let info = frame.info;
        if info.dependent {
            return Err(unsupported("an E-AC-3 stream carries dependent substreams"));
        }
        if info.substream != 0 {
            return Ok(());
        }
        let fscod = audio::ac3_rate_code(info.rate);
        let (codec, private) = if info.enhanced {
            (Codec::Eac3, audio::dec3(&info, fscod))
        } else {
            (Codec::Ac3, audio::dac3(&info, fscod))
        };
        self.set_audio(AudioSetup {
            codec,
            rate: info.rate,
            channels: info.channels,
            private,
        })?;
        if let Some(position) = self.audio_time(frame.offset, info.samples, info.rate, damage) {
            self.emit_audio(position, info.samples, info.rate, frame.data, out);
        }
        Ok(())
    }

    fn mpa_frame(
        &mut self,
        frame: RawFrame<MpaInfo>,
        damage: &mut Damage,
        out: &mut VecDeque<Packet>,
    ) -> Result<(), CodecError> {
        let info = frame.info;
        self.set_audio(AudioSetup {
            codec: info.codec(),
            rate: info.rate,
            channels: info.channels,
            private: Vec::new(),
        })?;
        if let Some(position) = self.audio_time(frame.offset, info.samples, info.rate, damage) {
            self.emit_audio(position, info.samples, info.rate, frame.data, out);
        }
        Ok(())
    }

    pub(super) fn timebase(&self) -> Timebase {
        match &self.body {
            Body::Audio {
                setup: Some(setup), ..
            } => Timebase {
                num: 1,
                den: setup.rate,
            },
            _ => TICKS,
        }
    }

    pub(super) fn info(&self) -> StreamInfo {
        let timebase = self.timebase();
        let mut info = StreamInfo {
            codec: Codec::Other("unreadable".to_string()),
            timebase,
            bitrate_bps: None,
            declared_packets: None,
            edit_list: Vec::new(),
            detail: StreamDetail::Data,
            config: StreamConfig {
                language: self.language.clone(),
                ..StreamConfig::default()
            },
        };
        match &self.body {
            Body::Video {
                setup: Some(setup), ..
            } => {
                let geometry = &setup.geometry;
                let frame_rate = match geometry.frame_rate {
                    Some((num, den)) => FrameRate::Constant { num, den },
                    None => self.estimated_rate(),
                };
                info.codec = setup.codec.clone();
                info.config.codec_private = setup.private.clone();
                info.detail = StreamDetail::Video(VideoParams {
                    width: geometry.width,
                    height: geometry.height,
                    frame_rate,
                    rotation: Rotation::None,
                    color_range: color_range(geometry.full_range),
                    primaries: geometry.primaries,
                    transfer: geometry.transfer,
                    matrix: geometry.matrix,
                    hdr: Hdr {
                        pq: geometry.transfer == 16,
                        hlg: geometry.transfer == 18,
                        ..Hdr::default()
                    },
                });
            }
            Body::Audio {
                setup: Some(setup), ..
            } => {
                info.codec = setup.codec.clone();
                info.config.codec_private = setup.private.clone();
                info.detail = StreamDetail::Audio(AudioParams {
                    sample_rate: setup.rate,
                    channels: setup.channels,
                });
            }
            Body::Skipped(kind, name) => {
                info.codec = Codec::Other(name.clone());
                info.detail = match kind {
                    StreamKind::Subtitle => StreamDetail::Subtitle,
                    StreamKind::Attachment => StreamDetail::Attachment,
                    StreamKind::Audio => StreamDetail::Audio(AudioParams {
                        sample_rate: 0,
                        channels: 0,
                    }),
                    StreamKind::Video => StreamDetail::Video(VideoParams {
                        width: 0,
                        height: 0,
                        frame_rate: FrameRate::Variable { average: None },
                        rotation: Rotation::None,
                        color_range: ColorRange::Unspecified,
                        primaries: 2,
                        transfer: 2,
                        matrix: 2,
                        hdr: Hdr::default(),
                    }),
                    StreamKind::Data => StreamDetail::Data,
                };
            }
            _ => {}
        }
        info
    }

    fn estimated_rate(&self) -> FrameRate {
        let total: i64 = self.deltas.iter().sum();
        let count = self.deltas.len() as i64;
        if count == 0 || total == 0 {
            return FrameRate::Variable { average: None };
        }
        let constant = self.deltas.iter().all(|delta| *delta == self.deltas[0]);
        let (num, den) = (90_000 * count as u64, total as u64);
        let divisor = gcd(num, den);
        let pair = ((num / divisor) as u32, (den / divisor) as u32);
        if constant && count >= 8 {
            FrameRate::Constant {
                num: pair.0,
                den: pair.1,
            }
        } else {
            FrameRate::Variable {
                average: Some(pair),
            }
        }
    }
}

struct Mpeg2Picture {
    reference: i64,
    bidirectional: bool,
    new_group: bool,
}

fn has_group_header(data: &[u8]) -> bool {
    data.windows(4).any(|window| window == [0, 0, 1, 0xB8])
}

fn gcd(a: u64, b: u64) -> u64 {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

fn build_nal_setup(family: Family, sets: &ParameterSets) -> Option<VideoSetup> {
    match family {
        Family::Avc => {
            let sps = annexb::parse_avc_sps(sets.sequence.first()?)?;
            Some(VideoSetup {
                codec: Codec::H264,
                private: annexb::avcc(sets, &sps),
                geometry: sps.picture,
            })
        }
        Family::Hevc => {
            let sps = annexb::parse_hevc_sps(sets.sequence.first()?)?;
            Some(VideoSetup {
                codec: Codec::Hevc,
                private: annexb::hvcc(sets, &sps),
                geometry: sps.picture,
            })
        }
    }
}

fn mpeg2_setup(sequence: mpeg2::Sequence) -> VideoSetup {
    VideoSetup {
        codec: if sequence.extension {
            Codec::Mpeg2Video
        } else {
            Codec::Other("MPEG-1 video".to_string())
        },
        private: Vec::new(),
        geometry: Geometry {
            width: sequence.width,
            height: sequence.height,
            frame_rate: sequence.frame_rate,
            primaries: sequence.primaries,
            transfer: sequence.transfer,
            matrix: sequence.matrix,
            full_range: None,
        },
    }
}
