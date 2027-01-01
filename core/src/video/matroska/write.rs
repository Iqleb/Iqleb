use std::io::SeekFrom;

use super::super::codec_config::{codec_delay, codec_delay_ns};
use super::super::container::Container;
use super::super::error::CodecError;
use super::super::language::{is_plain_iso639_2, iso639_2};
use super::super::packet::Packet;
use super::super::pipeline::{MuxSink, Muxer};
use super::super::plan::MuxerCaps;
use super::super::stream::{
    Chapter, Codec, ColorRange, ContainerInfo, FrameRate, Rotation, StreamDetail, StreamInfo,
};
use super::super::timestamp::{rescale, Timebase};
use super::codecs::id_for;
use super::ebml::*;

const NANOS: i128 = 1_000_000_000;
const SCALES: [u64; 4] = [1_000_000, 100_000, 10_000, 1_000];
const SEEK_HEAD_RESERVE: usize = VOID_MAX;
const CLUSTER_BYTES: usize = 5 << 20;
const HOLD_PER_STREAM: usize = 16;
const HOLD_LIMIT: usize = 1024;

struct Cue {
    time: u64,
    track: u64,
    cluster: usize,
}

pub struct MatroskaMuxer {
    caps: MuxerCaps,
    webm: bool,
    streams: Vec<StreamInfo>,
    shifts: Vec<i128>,
    offset_ns: i128,
    scale: u64,
    has_video: bool,
    held: Option<Vec<Packet>>,
    segment_start: u64,
    duration_at: u64,
    info_at: u64,
    tracks_at: u64,
    position: u64,
    cluster: Vec<u8>,
    cluster_time: Option<i64>,
    cluster_index: usize,
    cluster_positions: Vec<u64>,
    cues: Vec<Cue>,
    previous_frame: Option<Box<(usize, u64, i64)>>,
    end_ticks: i64,
    chapters: Vec<Chapter>,
    metadata: Vec<(String, String)>,
}

fn unsupported(text: impl Into<String>) -> CodecError {
    CodecError::Unsupported(text.into())
}

fn tick_ns(timebase: Timebase) -> (i128, i128) {
    (i128::from(timebase.num) * NANOS, i128::from(timebase.den))
}

fn pick_scale(streams: &[StreamInfo]) -> u64 {
    let exact = |scale: u64| {
        streams.iter().all(|s| {
            let (num, den) = tick_ns(s.timebase);
            num % (den * i128::from(scale)) == 0
        })
    };
    if let Some(scale) = SCALES.iter().find(|scale| exact(**scale)) {
        return *scale;
    }
    let finest = streams
        .iter()
        .map(|s| {
            let (num, den) = tick_ns(s.timebase);
            num / den
        })
        .min()
        .unwrap_or(1_000_000);
    SCALES
        .iter()
        .copied()
        .find(|scale| i128::from(*scale) <= finest)
        .unwrap_or(1_000)
}

fn edit_shift(stream: &StreamInfo) -> Result<i128, CodecError> {
    let mut empty = 0_i128;
    let mut normal = stream.edit_list.iter().skip_while(|segment| {
        let skip = segment.media_time < 0;
        if skip {
            empty += i128::from(segment.duration);
        }
        skip
    });
    let Some(first) = normal.next() else {
        return Ok(empty);
    };
    if normal.next().is_some() || first.rate_num != 1 || first.rate_den != 0 {
        return Err(unsupported(format!(
            "the {} stream has an edit list of {} segments, which Matroska cannot express without re-timing packets",
            stream.codec.name(),
            stream.edit_list.len()
        )));
    }
    let delay = i128::from(codec_delay(stream));
    let media_time = i128::from(first.media_time);
    Ok(empty
        - if media_time >= delay {
            media_time - delay
        } else {
            media_time
        })
}

pub(in crate::video) fn check_edit_lists(streams: &[StreamInfo]) -> Result<(), CodecError> {
    streams
        .iter()
        .try_for_each(|stream| edit_shift(stream).map(drop))
}

impl MatroskaMuxer {
    pub fn new(container: Container) -> Self {
        Self {
            caps: MuxerCaps::for_container(container),
            webm: container == Container::WebM,
            streams: Vec::new(),
            shifts: Vec::new(),
            offset_ns: 0,
            scale: 1_000_000,
            has_video: false,
            held: Some(Vec::new()),
            segment_start: 0,
            duration_at: 0,
            info_at: 0,
            tracks_at: 0,
            position: 0,
            cluster: Vec::new(),
            cluster_time: None,
            cluster_index: 0,
            cluster_positions: Vec::new(),
            cues: Vec::new(),
            previous_frame: None,
            end_ticks: 0,
            chapters: Vec::new(),
            metadata: Vec::new(),
        }
    }

    fn to_ns(&self, stream: usize, ticks: i64) -> i128 {
        let (num, den) = tick_ns(self.streams[stream].timebase);
        let shifted = i128::from(ticks) + self.shifts[stream];
        let scaled = shifted * num;
        let rounded = if scaled >= 0 {
            (scaled + den / 2) / den
        } else {
            (scaled - den / 2) / den
        };
        rounded + self.offset_ns
    }

    fn to_ticks(&self, ns: i128) -> i64 {
        let scale = i128::from(self.scale);
        ((ns + scale / 2).div_euclid(scale)).clamp(i128::from(i64::MIN), i128::from(i64::MAX))
            as i64
    }

    fn track_entry(&self, out: &mut Vec<u8>, index: usize) -> Result<(), CodecError> {
        let stream = &self.streams[index];
        let id = id_for(&stream.codec).ok_or_else(|| {
            unsupported(format!(
                "Matroska has no codec ID for {}",
                stream.codec.name()
            ))
        })?;
        let private = &stream.config.codec_private;
        let mut body = Vec::new();
        put_uint(&mut body, TRACK_NUMBER, index as u64 + 1);
        put_uint(&mut body, TRACK_UID, index as u64 + 1);
        put_uint(
            &mut body,
            TRACK_TYPE,
            if stream.video().is_some() { 1 } else { 2 },
        );
        put_uint(&mut body, FLAG_LACING, 0);
        if let Some(lang) = stream
            .config
            .language
            .as_deref()
            .filter(|lang| !lang.is_empty() && !lang.eq_ignore_ascii_case("und"))
        {
            if is_plain_iso639_2(lang) {
                put_text(&mut body, LANGUAGE, lang);
            } else {
                element(&mut body, LANGUAGE, &iso639_2(lang).unwrap_or(*b"und"));
                put_text(&mut body, LANGUAGE_BCP47, lang);
            }
        } else {
            put_text(&mut body, LANGUAGE, "und");
        }
        put_text(&mut body, CODEC_ID, id);
        if !private.is_empty() && !matches!(stream.codec, Codec::Vp8 | Codec::Vp9) {
            element(&mut body, CODEC_PRIVATE, private);
        }
        let delay = codec_delay_ns(stream);
        if delay > 0 {
            put_uint(&mut body, CODEC_DELAY, delay);
        }
        if stream.codec == Codec::Opus {
            put_uint(&mut body, SEEK_PRE_ROLL, 80_000_000);
        }
        match &stream.detail {
            StreamDetail::Video(video) => {
                if let FrameRate::Constant { num, den } = video.frame_rate {
                    if num > 0 {
                        put_uint(
                            &mut body,
                            DEFAULT_DURATION,
                            (u64::from(den) * 1_000_000_000 + u64::from(num) / 2) / u64::from(num),
                        );
                    }
                }
                if let (Some(dovi), false) = (&stream.config.dolby_vision, self.webm) {
                    let profile = dovi.get(2).map_or(0, |b| b >> 1);
                    let kind: &[u8; 4] = match profile {
                        0..=7 => b"dvcC",
                        8..=10 => b"dvvC",
                        _ => b"dvwC",
                    };
                    master(&mut body, BLOCK_ADDITION_MAPPING, |out| {
                        put_uint(out, BLOCK_ADD_ID_TYPE, u64::from(u32::from_be_bytes(*kind)));
                        element(out, BLOCK_ADD_ID_EXTRA_DATA, dovi);
                    });
                }
                master(&mut body, VIDEO, |out| {
                    put_uint(out, PIXEL_WIDTH, u64::from(video.width));
                    put_uint(out, PIXEL_HEIGHT, u64::from(video.height));
                    let mut colour = Vec::new();
                    for (id, code) in [
                        (MATRIX_COEFFICIENTS, video.matrix),
                        (TRANSFER_CHARACTERISTICS, video.transfer),
                        (PRIMARIES, video.primaries),
                    ] {
                        if code != 2 && (code != 0 || id == MATRIX_COEFFICIENTS) {
                            put_uint(&mut colour, id, u64::from(code));
                        }
                    }
                    match video.color_range {
                        ColorRange::Limited => put_uint(&mut colour, RANGE, 1),
                        ColorRange::Full => put_uint(&mut colour, RANGE, 2),
                        ColorRange::Unspecified => {}
                    }
                    if let Some((max_cll, max_fall)) = stream.config.light_level {
                        put_uint(&mut colour, MAX_CLL, u64::from(max_cll));
                        put_uint(&mut colour, MAX_FALL, u64::from(max_fall));
                    }
                    if let Some(mastering) = stream.config.mastering_display {
                        master(&mut colour, MASTERING_METADATA, |out| {
                            let points = [
                                mastering.primaries[0],
                                mastering.primaries[1],
                                mastering.primaries[2],
                                mastering.white_point,
                            ];
                            for (i, (x, y)) in points.iter().enumerate() {
                                put_float(out, CHROMATICITY[2 * i], f64::from(*x) / 50_000.0);
                                put_float(out, CHROMATICITY[2 * i + 1], f64::from(*y) / 50_000.0);
                            }
                            put_float(
                                out,
                                LUMINANCE_MAX,
                                f64::from(mastering.max_luminance) / 10_000.0,
                            );
                            put_float(
                                out,
                                LUMINANCE_MIN,
                                f64::from(mastering.min_luminance) / 10_000.0,
                            );
                        });
                    }
                    if !colour.is_empty() {
                        element(out, COLOUR, &colour);
                    }
                    let roll = match video.rotation {
                        Rotation::None => None,
                        Rotation::Quarter => Some(-90.0),
                        Rotation::Half => Some(180.0),
                        Rotation::ThreeQuarters => Some(90.0),
                    };
                    if let Some(roll) = roll {
                        master(out, PROJECTION, |out| {
                            put_uint(out, PROJECTION_TYPE, 0);
                            put_float(out, PROJECTION_POSE_ROLL, roll);
                        });
                    }
                });
            }
            StreamDetail::Audio(audio) => master(&mut body, AUDIO, |out| {
                put_float(out, SAMPLING_FREQUENCY, f64::from(audio.sample_rate));
                put_uint(out, CHANNELS, u64::from(audio.channels));
            }),
            _ => return Err(unsupported("only video and audio streams can be written")),
        }
        element(out, TRACK_ENTRY, &body);
        Ok(())
    }

    fn flush_cluster(&mut self, sink: &mut dyn MuxSink) -> Result<(), CodecError> {
        let Some(time) = self.cluster_time.take() else {
            return Ok(());
        };
        let mut body = Vec::new();
        put_uint(&mut body, CLUSTER_TIMESTAMP, time.max(0) as u64);
        body.append(&mut self.cluster);
        let mut out = Vec::new();
        element(&mut out, CLUSTER, &body);
        self.cluster_positions
            .push(self.position - self.segment_start);
        sink.write_all(&out)?;
        self.position += out.len() as u64;
        self.cluster_index += 1;
        Ok(())
    }

    fn emit(&mut self, sink: &mut dyn MuxSink, packet: &Packet) -> Result<(), CodecError> {
        let time = packet
            .pts
            .or(packet.dts)
            .ok_or_else(|| unsupported("a packet has no timestamp"))?;
        let ns = self.to_ns(packet.stream, time);
        if ns < 0 {
            return Err(unsupported(
                "a packet would start before zero, which Matroska cannot store",
            ));
        }
        let ticks = self.to_ticks(ns);
        let video = self.streams[packet.stream].video().is_some();
        let one_second = (1_000_000_000 / self.scale) as i64;
        let start_new = match self.cluster_time {
            None => true,
            Some(start) => {
                let relative = ticks - start;
                relative < i64::from(i16::MIN)
                    || relative > i64::from(i16::MAX)
                    || self.cluster.len() >= CLUSTER_BYTES
                    || (relative >= one_second && (!self.has_video || (video && packet.keyframe)))
            }
        };
        if start_new {
            self.flush_cluster(sink)?;
            self.cluster_time = Some(ticks);
        }
        let start = self.cluster_time.unwrap_or(ticks);
        let keyframe = packet.keyframe || !video;
        if (video && packet.keyframe) || (!self.has_video && start_new) {
            self.cues.push(Cue {
                time: ticks as u64,
                track: packet.stream as u64 + 1,
                cluster: self.cluster_index,
            });
        }
        let mut block = Vec::new();
        put_size(&mut block, packet.stream as u64 + 1);
        block.extend_from_slice(&((ticks - start) as i16).to_be_bytes());
        let previous = self
            .previous_frame
            .as_deref()
            .copied()
            .filter(|(stream, ..)| video && *stream == packet.stream);
        let timed = previous
            .is_some_and(|(_, duration, _)| packet.duration.abs_diff(duration) > duration / 4);
        block.push(if keyframe && !timed { 0x80 } else { 0 });
        block.extend_from_slice(&packet.data);
        let length = rescale(
            i64::try_from(packet.duration).unwrap_or(i64::MAX),
            self.streams[packet.stream].timebase,
            Timebase {
                num: 1,
                den: 1_000_000_000,
            },
        );
        let end = self.to_ticks(ns + i128::from(length));
        self.end_ticks = self.end_ticks.max(end);
        match previous.filter(|_| timed && end > ticks) {
            Some((.., before)) => {
                let mut group = Vec::new();
                element(&mut group, BLOCK, &block);
                put_uint(&mut group, BLOCK_DURATION, (end - ticks) as u64);
                if !keyframe {
                    element(&mut group, REFERENCE_BLOCK, &(before - ticks).to_be_bytes());
                }
                element(&mut self.cluster, BLOCK_GROUP, &group);
            }
            None => {
                if timed && keyframe {
                    let flags = block.len() - packet.data.len() - 1;
                    block[flags] = 0x80;
                }
                element(&mut self.cluster, SIMPLE_BLOCK, &block);
            }
        }
        if video {
            self.previous_frame = Some(Box::new((packet.stream, packet.duration, ticks)));
        }
        Ok(())
    }

    fn release(&mut self, sink: &mut dyn MuxSink) -> Result<(), CodecError> {
        let Some(held) = self.held.take() else {
            return Ok(());
        };
        let earliest = (0..self.streams.len())
            .filter_map(|stream| {
                held.iter()
                    .filter(|p| p.stream == stream)
                    .filter_map(|p| p.pts.or(p.dts))
                    .min()
                    .map(|time| self.to_ns(stream, time))
            })
            .min()
            .unwrap_or(0);
        self.offset_ns = (-earliest).max(0);
        for packet in &held {
            self.emit(sink, packet)?;
        }
        Ok(())
    }
}

impl Muxer for MatroskaMuxer {
    fn caps(&self) -> &MuxerCaps {
        &self.caps
    }

    fn begin(&mut self, sink: &mut dyn MuxSink, output: &ContainerInfo) -> Result<(), CodecError> {
        self.streams = output.streams.clone();
        self.shifts = self
            .streams
            .iter()
            .map(edit_shift)
            .collect::<Result<_, _>>()?;
        self.scale = pick_scale(&self.streams);
        self.has_video = self.streams.iter().any(|s| s.video().is_some());
        self.chapters = output.chapters.clone();
        self.metadata = output.metadata.clone();
        let mut out = Vec::new();
        master(&mut out, EBML, |out| {
            put_uint(out, 0x4286, 1);
            put_uint(out, 0x42F7, 1);
            put_uint(out, 0x42F2, 4);
            put_uint(out, 0x42F3, 8);
            put_text(out, DOC_TYPE, if self.webm { "webm" } else { "matroska" });
            put_uint(out, 0x4287, 4);
            put_uint(out, 0x4285, 2);
        });
        put_id(&mut out, SEGMENT);
        put_size8(&mut out, 0);
        self.segment_start = out.len() as u64;
        void(&mut out, SEEK_HEAD_RESERVE);
        self.info_at = out.len() as u64 - self.segment_start;
        let mut info = Vec::new();
        put_uint(&mut info, TIMESTAMP_SCALE, self.scale);
        put_text(&mut info, MUXING_APP, "Iqleb");
        put_text(&mut info, WRITING_APP, "Iqleb");
        if let Some((_, title)) = self.metadata.iter().find(|(name, _)| name == "title") {
            put_text(&mut info, TITLE, title);
        }
        let duration_offset = info.len() as u64 + 3;
        put_float(&mut info, DURATION, 0.0);
        put_id(&mut out, INFO);
        put_size8(&mut out, info.len() as u64);
        self.duration_at = out.len() as u64 + duration_offset;
        out.extend_from_slice(&info);
        self.tracks_at = out.len() as u64 - self.segment_start;
        let mut tracks = Vec::new();
        for index in 0..self.streams.len() {
            self.track_entry(&mut tracks, index)?;
        }
        element(&mut out, TRACKS, &tracks);
        sink.write_all(&out)?;
        self.position = out.len() as u64;
        Ok(())
    }

    fn write_packet(&mut self, sink: &mut dyn MuxSink, packet: &Packet) -> Result<(), CodecError> {
        if let Some(held) = &mut self.held {
            held.push(packet.clone());
            let ready = held.len() >= HOLD_LIMIT
                || (0..self.streams.len())
                    .all(|s| held.iter().filter(|p| p.stream == s).count() >= HOLD_PER_STREAM);
            if ready {
                self.release(sink)?;
            }
            return Ok(());
        }
        self.emit(sink, packet)
    }

    fn finish(&mut self, sink: &mut dyn MuxSink) -> Result<(), CodecError> {
        self.release(sink)?;
        self.flush_cluster(sink)?;
        let cues_at = self.position - self.segment_start;
        let mut tail = Vec::new();
        master(&mut tail, CUES, |out| {
            for cue in &self.cues {
                master(out, CUE_POINT, |out| {
                    put_uint(out, CUE_TIME, cue.time);
                    master(out, CUE_TRACK_POSITIONS, |out| {
                        put_uint(out, CUE_TRACK, cue.track);
                        put_uint(
                            out,
                            CUE_CLUSTER_POSITION,
                            self.cluster_positions
                                .get(cue.cluster)
                                .copied()
                                .unwrap_or(0),
                        );
                    });
                });
            }
        });
        let chapters_at = (!self.chapters.is_empty())
            .then(|| self.position - self.segment_start + tail.len() as u64);
        if !self.chapters.is_empty() {
            master(&mut tail, CHAPTERS, |out| {
                master(out, EDITION_ENTRY, |out| {
                    for (i, chapter) in self.chapters.iter().enumerate() {
                        master(out, CHAPTER_ATOM, |out| {
                            put_uint(out, CHAPTER_UID, i as u64 + 1);
                            put_uint(out, CHAPTER_TIME_START, chapter.start_micros * 1000);
                            put_uint(out, CHAPTER_TIME_END, chapter.end_micros * 1000);
                            if let Some(title) = &chapter.title {
                                master(out, CHAPTER_DISPLAY, |out| {
                                    put_text(out, CHAP_STRING, title);
                                    put_text(out, CHAP_LANGUAGE, "und");
                                });
                            }
                        });
                    }
                });
            });
        }
        let tags: Vec<&(String, String)> = self
            .metadata
            .iter()
            .filter(|(name, _)| name != "title")
            .collect();
        let tags_at =
            (!tags.is_empty()).then(|| self.position - self.segment_start + tail.len() as u64);
        if !tags.is_empty() {
            master(&mut tail, TAGS, |out| {
                master(out, TAG, |out| {
                    master(out, TARGETS, |out| put_uint(out, TARGET_TYPE_VALUE, 50));
                    for (name, value) in &tags {
                        master(out, SIMPLE_TAG, |out| {
                            put_text(out, TAG_NAME, &name.to_uppercase());
                            put_text(out, TAG_STRING, value);
                        });
                    }
                });
            });
        }
        sink.write_all(&tail)?;
        self.position += tail.len() as u64;
        let mut seek_head = Vec::new();
        master(&mut seek_head, SEEK_HEAD, |out| {
            let entries = [
                (INFO, Some(self.info_at)),
                (TRACKS, Some(self.tracks_at)),
                (CUES, Some(cues_at)),
                (CHAPTERS, chapters_at),
                (TAGS, tags_at),
            ];
            for (id, at) in entries {
                if let Some(at) = at {
                    master(out, SEEK, |out| {
                        let mut raw = Vec::new();
                        put_id(&mut raw, id);
                        element(out, SEEK_ID, &raw);
                        put_uint(out, SEEK_POSITION, at);
                    });
                }
            }
        });
        let spare = SEEK_HEAD_RESERVE - seek_head.len();
        void(&mut seek_head, spare);
        sink.seek(SeekFrom::Start(self.segment_start - 8))?;
        let mut size = Vec::new();
        put_size8(&mut size, self.position - self.segment_start);
        sink.write_all(&size)?;
        sink.write_all(&seek_head)?;
        sink.seek(SeekFrom::Start(self.duration_at))?;
        sink.write_all(&(self.end_ticks.max(0) as f64).to_be_bytes())?;
        sink.seek(SeekFrom::End(0))?;
        Ok(())
    }

    fn working_set_bytes(&self) -> usize {
        self.cluster.capacity()
            + self
                .held
                .as_ref()
                .map_or(0, |held| held.iter().map(|p| p.data.len()).sum())
            + self.cues.capacity() * std::mem::size_of::<Cue>()
    }
}
