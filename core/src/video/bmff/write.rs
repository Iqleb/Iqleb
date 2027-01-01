use std::io::SeekFrom;

use super::super::codec_config::{
    codec_delay, dfla_from_flac, dops_from_opus_head, vpcc_from_keyframe, AlacTiming,
};
use super::super::container::Container;
use super::super::error::CodecError;
use super::super::language::iso639_2;
use super::super::mpeg::full_range;
use super::super::packet::Packet;
use super::super::pipeline::{MuxSink, Muxer};
use super::super::plan::MuxerCaps;
use super::super::stream::{
    Chapter, Codec, ColorRange, ContainerInfo, EditSegment, Rotation, StreamDetail, StreamInfo,
    StreamKind,
};
use super::super::timestamp::{rescale, Timebase};
use super::boxes::{put, put_descriptor, put_full, FourCc};
use super::metadata::{write_quicktime_meta, write_udta};

const COPY_BLOCK: usize = 1 << 20;
const MDAT_HEADER: u64 = 16;
const DEFAULT_D263: &[u8] = b"iqlb\0\x0A\0";
const DEFAULT_DAMR: &[u8] = b"iqlb\0\x81\xFF\0\x01";
const DEFAULT_TX3G: &[u8] = &[
    0, 0, 0, 0, 1, 0xFF, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 18, 0xFF, 0xFF,
    0xFF, 0xFF, 0, 0, 0, 18, b'f', b't', b'a', b'b', 0, 1, 0, 1, 5, b'S', b'e', b'r', b'i', b'f',
];
const SAMPLE_BYTES: usize = std::mem::size_of::<SampleOut>();

#[derive(Debug, Clone, Copy)]
struct SampleOut {
    size: u32,
    pts: i64,
    dts: Option<i64>,
    duration: u64,
    sync: bool,
}

struct TrackOut {
    stream: StreamInfo,
    timescale: u32,
    scale: i64,
    samples: Vec<SampleOut>,
    chunks: Vec<(u64, u32)>,
    bytes: u64,
    first_keyframe: Option<Vec<u8>>,
    retimed: Option<Retimed>,
}

struct Retimed {
    alac: AlacTiming,
    source: Timebase,
    next: Option<i64>,
}

impl Retimed {
    fn new(stream: &StreamInfo) -> Option<Self> {
        if stream.codec != Codec::Alac || !stream.edit_list.is_empty() {
            return None;
        }
        let alac = AlacTiming::new(&stream.config.codec_private)?;
        let retimed = Self {
            alac,
            source: stream.timebase,
            next: None,
        };
        (retimed.target() != stream.timebase).then_some(retimed)
    }

    fn target(&self) -> Timebase {
        Timebase {
            num: 1,
            den: self.alac.sample_rate,
        }
    }

    fn place(&mut self, pts: i64, packet: &[u8]) -> (i64, u64) {
        let samples = self.alac.packet_samples(packet);
        let stated = rescale(pts, self.source, self.target());
        let tick = rescale(1, self.source, self.target()).saturating_add(1);
        let start = self
            .next
            .filter(|next| stated <= next.saturating_add(tick))
            .unwrap_or(stated);
        self.next = Some(start.saturating_add(i64::from(samples)));
        (start, u64::from(samples))
    }
}

struct Timing {
    durations: Vec<u64>,
    offsets: Vec<i64>,
    edits: Vec<(u64, i64)>,
    media_duration: u64,
}

pub struct BmffMuxer {
    caps: MuxerCaps,
    container: Container,
    quicktime: bool,
    m4a: bool,
    tracks: Vec<TrackOut>,
    chapters: Vec<Chapter>,
    metadata: Vec<(String, String)>,
    mdat_start: u64,
    position: u64,
    last_stream: Option<usize>,
}

fn unsupported(text: String) -> CodecError {
    CodecError::Unsupported(text)
}

fn u16_of(value: u32, what: &str) -> Result<u16, CodecError> {
    u16::try_from(value).map_err(|_| unsupported(format!("the {what} does not fit an MP4 header")))
}

impl BmffMuxer {
    pub fn new(container: Container) -> Self {
        Self {
            caps: MuxerCaps::for_container(container),
            container,
            quicktime: container == Container::Mov,
            m4a: false,
            tracks: Vec::new(),
            chapters: Vec::new(),
            metadata: Vec::new(),
            mdat_start: 0,
            position: 0,
            last_stream: None,
        }
    }

    pub fn m4a() -> Self {
        let mut muxer = Self::new(Container::Mp4);
        muxer.m4a = true;
        muxer.caps = MuxerCaps {
            container: "M4A",
            codecs: vec![Codec::Aac, Codec::Alac],
            chapters: false,
            metadata: true,
            timed_text: false,
            audio_only: true,
        };
        muxer
    }

    fn ftyp(&self) -> Vec<u8> {
        let has = |codec: Codec| self.tracks.iter().any(|t| t.stream.codec == codec);
        let mut out = Vec::new();
        put(&mut out, b"ftyp", |out| match self.container {
            _ if self.m4a => out.extend_from_slice(b"M4A \0\0\0\0M4A mp42isom"),
            Container::Mov => out.extend_from_slice(b"qt  \0\0\x02\0qt  "),
            Container::M4v => out.extend_from_slice(b"M4V \0\0\0\0M4V mp42isom"),
            Container::ThreeG2 => out.extend_from_slice(b"3g2a\0\0\0\x003g2a"),
            Container::ThreeGp => {
                let brand: &[u8; 4] = if has(Codec::H264) {
                    b"3gp6"
                } else if has(Codec::AmrWb) {
                    b"3gp5"
                } else {
                    b"3gp4"
                };
                out.extend_from_slice(brand);
                out.extend_from_slice(&[0; 4]);
                out.extend_from_slice(brand);
            }
            _ => {
                out.extend_from_slice(b"isom\0\0\x02\0isomiso2");
                if has(Codec::H264) {
                    out.extend_from_slice(b"avc1");
                }
                if has(Codec::Av1) {
                    out.extend_from_slice(b"av01");
                }
                out.extend_from_slice(b"mp41");
            }
        });
        out
    }
}

fn timing(track: &TrackOut) -> Timing {
    let scale = track.scale;
    let samples = &track.samples;
    let pts: Vec<i64> = samples.iter().map(|s| s.pts * scale).collect();
    let dts: Vec<i64> = if samples.iter().all(|s| s.dts.is_some()) {
        samples
            .iter()
            .map(|s| s.dts.unwrap_or_default() * scale)
            .collect()
    } else {
        let mut sorted = pts.clone();
        sorted.sort_unstable();
        let delay = sorted
            .iter()
            .zip(&pts)
            .map(|(s, p)| s - p)
            .max()
            .unwrap_or(0)
            .max(0);
        sorted.iter().map(|s| s - delay).collect()
    };
    let durations: Vec<u64> = samples
        .iter()
        .enumerate()
        .map(|(i, _)| match dts.get(i + 1) {
            Some(next) => (next - dts[i]).max(0) as u64,
            None if samples[i].duration > 0 => samples[i].duration * scale as u64,
            None => i
                .checked_sub(1)
                .map_or(0, |prev| (dts[i] - dts[prev]).max(0) as u64),
        })
        .collect();
    let offsets: Vec<i64> = pts.iter().zip(&dts).map(|(p, d)| p - d).collect();
    let first_dts = dts.first().copied().unwrap_or(0);
    let media_duration: u64 = durations.iter().sum();
    let end = pts
        .iter()
        .zip(&durations)
        .map(|(p, d)| p + *d as i64)
        .max()
        .unwrap_or(0);
    let edits = if track.stream.edit_list.is_empty() {
        let delay = codec_delay(&track.stream) * scale;
        let start = pts.iter().copied().min().unwrap_or(0).max(0);
        let media_time = start - first_dts + delay;
        let span = (end - start - delay).max(0) as u64;
        match (start, media_time) {
            (0, 0) => Vec::new(),
            (0, _) => vec![(span, media_time)],
            _ => vec![(start as u64, -1), (span, media_time)],
        }
    } else {
        track
            .stream
            .edit_list
            .iter()
            .map(
                |EditSegment {
                     media_time,
                     duration,
                     ..
                 }| {
                    let time = if *media_time < 0 {
                        -1
                    } else {
                        (media_time * scale - first_dts).max(0)
                    };
                    let span = if *duration == 0 && *media_time >= 0 {
                        (end - first_dts - time).max(0) as u64
                    } else {
                        duration * scale as u64
                    };
                    (span, time)
                },
            )
            .collect()
    };
    Timing {
        durations,
        offsets,
        edits,
        media_duration,
    }
}

fn runs<T: PartialEq + Copy>(values: impl Iterator<Item = T>) -> Vec<(u32, T)> {
    let mut out: Vec<(u32, T)> = Vec::new();
    for value in values {
        match out.last_mut() {
            Some((count, last)) if *last == value => *count += 1,
            _ => out.push((1, value)),
        }
    }
    out
}

fn matrix(rotation: Rotation, width: u32, height: u32) -> [i32; 9] {
    const ONE: i32 = 0x1_0000;
    let (w, h) = ((width as i32) << 16, (height as i32) << 16);
    let (a, b, c, d, x, y) = match rotation {
        Rotation::None => (ONE, 0, 0, ONE, 0, 0),
        Rotation::Quarter => (0, ONE, -ONE, 0, h, 0),
        Rotation::Half => (-ONE, 0, 0, -ONE, w, h),
        Rotation::ThreeQuarters => (0, -ONE, ONE, 0, 0, w),
    };
    [a, b, 0, c, d, 0, x, y, 0x4000_0000]
}

fn esds(out: &mut Vec<u8>, object: u8, video: bool, config: &[u8], track: &TrackOut, seconds: f64) {
    let average = if seconds > 0.0 {
        (track.bytes as f64 * 8.0 / seconds) as u32
    } else {
        0
    };
    let largest = track.samples.iter().map(|s| s.size).max().unwrap_or(0);
    put_full(out, b"esds", 0, 0, |out| {
        let mut decoder = vec![object, if video { 0x11 } else { 0x15 }];
        decoder.extend_from_slice(&largest.to_be_bytes()[1..]);
        decoder.extend_from_slice(&average.to_be_bytes());
        decoder.extend_from_slice(&average.to_be_bytes());
        if !config.is_empty() {
            put_descriptor(&mut decoder, 5, config);
        }
        let mut es = vec![0, 0, 0];
        put_descriptor(&mut es, 4, &decoder);
        put_descriptor(&mut es, 6, &[2]);
        put_descriptor(out, 3, &es);
    });
}

impl BmffMuxer {
    fn visual_entry(
        &self,
        out: &mut Vec<u8>,
        track: &TrackOut,
        seconds: f64,
    ) -> Result<(), CodecError> {
        let stream = &track.stream;
        let Some(video) = stream.video() else {
            return Err(unsupported(
                "a video stream lacks its picture size".to_string(),
            ));
        };
        let config = &stream.config.codec_private;
        let source = stream.config.sample_entry;
        let need_config = |name: &str| {
            if config.is_empty() {
                Err(unsupported(format!(
                    "the {name} stream has no decoder configuration to write"
                )))
            } else {
                Ok(())
            }
        };
        let fourcc: FourCc = match &stream.codec {
            Codec::H264 => {
                need_config("H.264")?;
                match source {
                    Some(code) if &code == b"avc3" => *b"avc3",
                    _ => *b"avc1",
                }
            }
            Codec::Hevc => {
                need_config("HEVC")?;
                match source {
                    Some(code) if &code == b"hev1" && !self.quicktime => *b"hev1",
                    _ => *b"hvc1",
                }
            }
            Codec::Av1 => {
                need_config("AV1")?;
                *b"av01"
            }
            Codec::Vp9 => *b"vp09",
            Codec::Mpeg4Visual | Codec::Mpeg2Video => *b"mp4v",
            Codec::H263 => *b"s263",
            other => return Err(unsupported(format!("MP4 cannot carry {}", other.name()))),
        };
        let width = u16_of(video.width, "picture width")?;
        let height = u16_of(video.height, "picture height")?;
        let vpcc = match &stream.codec {
            Codec::Vp9 if config.is_empty() => Some(
                track
                    .first_keyframe
                    .as_deref()
                    .and_then(|frame| vpcc_from_keyframe(frame, video))
                    .ok_or_else(|| {
                        unsupported(
                            "the VP9 stream's first keyframe has no readable header".to_string(),
                        )
                    })?,
            ),
            _ => None,
        };
        put(out, &fourcc, |out| {
            out.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 1]);
            out.extend_from_slice(&[0; 16]);
            out.extend_from_slice(&width.to_be_bytes());
            out.extend_from_slice(&height.to_be_bytes());
            out.extend_from_slice(&0x0048_0000_u32.to_be_bytes());
            out.extend_from_slice(&0x0048_0000_u32.to_be_bytes());
            out.extend_from_slice(&[0, 0, 0, 0, 0, 1]);
            out.extend_from_slice(&[0; 32]);
            out.extend_from_slice(&[0, 0x18, 0xFF, 0xFF]);
            match &stream.codec {
                Codec::H264 => put(out, b"avcC", |out| out.extend_from_slice(config)),
                Codec::Hevc => put(out, b"hvcC", |out| out.extend_from_slice(config)),
                Codec::Av1 => put(out, b"av1C", |out| out.extend_from_slice(config)),
                Codec::Vp9 => put(out, b"vpcC", |out| {
                    out.extend_from_slice(vpcc.as_deref().unwrap_or(config));
                }),
                Codec::Mpeg4Visual => esds(out, 0x20, true, config, track, seconds),
                Codec::H263 => put(out, b"d263", |out| {
                    out.extend_from_slice(if config.is_empty() {
                        DEFAULT_D263
                    } else {
                        config
                    });
                }),
                _ => esds(out, 0x61, true, config, track, seconds),
            }
            let unspecified = video.color_range == ColorRange::Unspecified
                && video.matrix == 2
                && [video.primaries, video.transfer]
                    .iter()
                    .all(|code| *code == 2 || *code == 0);
            if !unspecified {
                put(out, b"colr", |out| {
                    out.extend_from_slice(if self.quicktime { b"nclc" } else { b"nclx" });
                    for code in [video.primaries, video.transfer, video.matrix] {
                        out.extend_from_slice(&u16::from(code).to_be_bytes());
                    }
                    if !self.quicktime {
                        let full = match video.color_range {
                            ColorRange::Full => true,
                            ColorRange::Limited => false,
                            ColorRange::Unspecified => {
                                full_range(&stream.codec, vpcc.as_deref().unwrap_or(config))
                            }
                        };
                        out.push(u8::from(full) << 7);
                    }
                });
            }
            if let Some(mastering) = stream.config.mastering_display {
                put(out, b"mdcv", |out| {
                    for (x, y) in [
                        mastering.primaries[1],
                        mastering.primaries[2],
                        mastering.primaries[0],
                    ] {
                        out.extend_from_slice(&x.to_be_bytes());
                        out.extend_from_slice(&y.to_be_bytes());
                    }
                    out.extend_from_slice(&mastering.white_point.0.to_be_bytes());
                    out.extend_from_slice(&mastering.white_point.1.to_be_bytes());
                    out.extend_from_slice(&mastering.max_luminance.to_be_bytes());
                    out.extend_from_slice(&mastering.min_luminance.to_be_bytes());
                });
            }
            if let Some((max_cll, max_fall)) = stream.config.light_level {
                put(out, b"clli", |out| {
                    out.extend_from_slice(&max_cll.to_be_bytes());
                    out.extend_from_slice(&max_fall.to_be_bytes());
                });
            }
            if let Some(dovi) = &stream.config.dolby_vision {
                let profile = dovi.get(2).map_or(0, |byte| byte >> 1);
                let name: &FourCc = match profile {
                    0..=7 => b"dvcC",
                    8..=10 => b"dvvC",
                    _ => b"dvwC",
                };
                put(out, name, |out| out.extend_from_slice(dovi));
            }
        });
        Ok(())
    }

    fn audio_entry(
        &self,
        out: &mut Vec<u8>,
        track: &TrackOut,
        seconds: f64,
    ) -> Result<(), CodecError> {
        let stream = &track.stream;
        let Some(audio) = stream.audio() else {
            return Err(unsupported(
                "an audio stream lacks its sample rate".to_string(),
            ));
        };
        let config = &stream.config.codec_private;
        let missing = |name: &str| {
            unsupported(format!(
                "the {name} stream has no decoder configuration to write"
            ))
        };
        let channels = audio.channels;
        let rate_field = if audio.sample_rate <= 0xFFFF {
            audio.sample_rate << 16
        } else {
            0
        };
        let wave_aac = self.quicktime && stream.codec == Codec::Aac;
        let fourcc: FourCc = match &stream.codec {
            Codec::Aac if config.is_empty() => return Err(missing("AAC")),
            Codec::Aac => *b"mp4a",
            Codec::Mp3 if self.quicktime => *b".mp3",
            Codec::Mp3 | Codec::Mp2 => *b"mp4a",
            Codec::Ac3 => *b"ac-3",
            Codec::Eac3 => *b"ec-3",
            Codec::Opus => *b"Opus",
            Codec::Flac => *b"fLaC",
            Codec::Alac => *b"alac",
            Codec::AmrNb => *b"samr",
            Codec::AmrWb => *b"sawb",
            other => return Err(unsupported(format!("MP4 cannot carry {}", other.name()))),
        };
        let child: Vec<u8> = match &stream.codec {
            Codec::Opus => {
                let dops = dops_from_opus_head(config).ok_or_else(|| missing("Opus"))?;
                let mut out = Vec::new();
                put(&mut out, b"dOps", |out| out.extend_from_slice(&dops));
                out
            }
            Codec::Flac => {
                let blocks = dfla_from_flac(config).ok_or_else(|| missing("FLAC"))?;
                let mut out = Vec::new();
                put_full(&mut out, b"dfLa", 0, 0, |out| out.extend_from_slice(blocks));
                out
            }
            Codec::Alac if config.len() < 24 => return Err(missing("ALAC")),
            Codec::Alac => {
                let mut out = Vec::new();
                put_full(&mut out, b"alac", 0, 0, |out| out.extend_from_slice(config));
                out
            }
            Codec::Aac if !wave_aac => {
                let mut out = Vec::new();
                esds(&mut out, 0x40, false, config, track, seconds);
                out
            }
            Codec::Mp3 | Codec::Mp2 if !self.quicktime => {
                let mut out = Vec::new();
                esds(&mut out, 0x6B, false, &[], track, seconds);
                out
            }
            Codec::Ac3 | Codec::Eac3 => {
                let derived = track
                    .first_keyframe
                    .as_deref()
                    .and_then(super::super::mpeg::ac3_config);
                let boxed = if config.is_empty() {
                    derived.ok_or_else(|| missing(stream.codec.name()))?
                } else {
                    config.clone()
                };
                let mut out = Vec::new();
                let name: &FourCc = if stream.codec == Codec::Ac3 {
                    b"dac3"
                } else {
                    b"dec3"
                };
                put(&mut out, name, |out| out.extend_from_slice(&boxed));
                out
            }
            Codec::AmrNb | Codec::AmrWb => {
                let mut out = Vec::new();
                put(&mut out, b"damr", |out| {
                    out.extend_from_slice(if config.is_empty() {
                        DEFAULT_DAMR
                    } else {
                        config
                    });
                });
                out
            }
            _ => Vec::new(),
        };
        put(out, &fourcc, |out| {
            out.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 1]);
            out.extend_from_slice(&u16::from(wave_aac).to_be_bytes());
            out.extend_from_slice(&[0; 6]);
            out.extend_from_slice(&channels.to_be_bytes());
            out.extend_from_slice(&16_u16.to_be_bytes());
            out.extend_from_slice(if wave_aac {
                &[0xFF, 0xFE, 0, 0]
            } else {
                &[0; 4]
            });
            out.extend_from_slice(&rate_field.to_be_bytes());
            if wave_aac {
                out.extend_from_slice(&1024_u32.to_be_bytes());
                out.extend_from_slice(&[0; 8]);
                out.extend_from_slice(&2_u32.to_be_bytes());
                put(out, b"wave", |out| {
                    put(out, b"frma", |out| out.extend_from_slice(b"mp4a"));
                    put(out, b"mp4a", |out| out.extend_from_slice(&[0; 4]));
                    esds(out, 0x40, false, config, track, seconds);
                    put(out, &[0; 4], |_| {});
                });
            }
            out.extend_from_slice(&child);
        });
        Ok(())
    }

    fn text_entry(out: &mut Vec<u8>, track: &TrackOut) {
        let config = &track.stream.config.codec_private;
        put(out, b"tx3g", |out| {
            out.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 1]);
            out.extend_from_slice(if config.is_empty() {
                DEFAULT_TX3G
            } else {
                config
            });
        });
    }

    fn trak(
        &self,
        out: &mut Vec<u8>,
        index: usize,
        movie: Timebase,
        shift: u64,
        co64: bool,
    ) -> Result<u64, CodecError> {
        let track = &self.tracks[index];
        let timing = timing(track);
        let media = Timebase {
            num: 1,
            den: track.timescale,
        };
        let to_movie = |ticks: u64| {
            rescale(i64::try_from(ticks).unwrap_or(i64::MAX), media, movie).max(0) as u64
        };
        let edit_total: u64 = timing
            .edits
            .iter()
            .map(|(duration, _)| to_movie(*duration))
            .sum();
        let track_duration = if timing.edits.is_empty() {
            to_movie(timing.media_duration)
        } else {
            edit_total
        };
        let seconds = timing.media_duration as f64 / f64::from(track.timescale);
        let mut entry = Vec::new();
        let video = track.stream.video().cloned();
        let text = track.stream.kind() == StreamKind::Subtitle;
        if video.is_some() {
            self.visual_entry(&mut entry, track, seconds)?;
        } else if text {
            Self::text_entry(&mut entry, track);
        } else {
            self.audio_entry(&mut entry, track, seconds)?;
        }
        let wide = |value: u64| value > u64::from(u32::MAX);
        put(out, b"trak", |out| {
            let version = u8::from(wide(track_duration));
            put_full(out, b"tkhd", version, 3, |out| {
                out.extend_from_slice(if version == 1 { &[0; 16] } else { &[0; 8] });
                out.extend_from_slice(&(index as u32 + 1).to_be_bytes());
                out.extend_from_slice(&[0; 4]);
                if version == 1 {
                    out.extend_from_slice(&track_duration.to_be_bytes());
                } else {
                    out.extend_from_slice(&(track_duration as u32).to_be_bytes());
                }
                out.extend_from_slice(&[0; 8]);
                out.extend_from_slice(&[0, 0, 0, 0]);
                out.extend_from_slice(if video.is_some() || text {
                    &[0, 0, 0, 0]
                } else {
                    &[1, 0, 0, 0]
                });
                let (rotation, width, height) = video
                    .as_ref()
                    .map_or((Rotation::None, 0, 0), |v| (v.rotation, v.width, v.height));
                for value in matrix(rotation, width, height) {
                    out.extend_from_slice(&value.to_be_bytes());
                }
                out.extend_from_slice(&(width << 16).to_be_bytes());
                out.extend_from_slice(&(height << 16).to_be_bytes());
            });
            if !timing.edits.is_empty() {
                put(out, b"edts", |out| {
                    let long = timing
                        .edits
                        .iter()
                        .any(|(d, t)| wide(to_movie(*d)) || i32::try_from(*t).is_err());
                    put_full(out, b"elst", u8::from(long), 0, |out| {
                        out.extend_from_slice(&(timing.edits.len() as u32).to_be_bytes());
                        for (duration, time) in &timing.edits {
                            if long {
                                out.extend_from_slice(&to_movie(*duration).to_be_bytes());
                                out.extend_from_slice(&time.to_be_bytes());
                            } else {
                                out.extend_from_slice(&(to_movie(*duration) as u32).to_be_bytes());
                                out.extend_from_slice(&(*time as i32).to_be_bytes());
                            }
                            out.extend_from_slice(&[0, 1, 0, 0]);
                        }
                    });
                });
            }
            put(out, b"mdia", |out| {
                let version = u8::from(wide(timing.media_duration));
                put_full(out, b"mdhd", version, 0, |out| {
                    out.extend_from_slice(if version == 1 { &[0; 16] } else { &[0; 8] });
                    out.extend_from_slice(&track.timescale.to_be_bytes());
                    if version == 1 {
                        out.extend_from_slice(&timing.media_duration.to_be_bytes());
                    } else {
                        out.extend_from_slice(&(timing.media_duration as u32).to_be_bytes());
                    }
                    let code = track
                        .stream
                        .config
                        .language
                        .as_deref()
                        .and_then(iso639_2)
                        .unwrap_or(*b"und");
                    let packed = code
                        .into_iter()
                        .fold(0_u16, |acc, b| (acc << 5) | u16::from(b - 0x60));
                    out.extend_from_slice(&packed.to_be_bytes());
                    out.extend_from_slice(&[0, 0]);
                });
                put_full(out, b"hdlr", 0, 0, |out| {
                    out.extend_from_slice(if self.quicktime { b"mhlr" } else { &[0; 4] });
                    out.extend_from_slice(match (video.is_some(), text, self.quicktime) {
                        (true, _, _) => b"vide",
                        (_, true, true) => b"sbtl",
                        (_, true, false) => b"text",
                        _ => b"soun",
                    });
                    out.extend_from_slice(&[0; 13]);
                });
                put(out, b"minf", |out| {
                    if video.is_some() {
                        put_full(out, b"vmhd", 0, 1, |out| out.extend_from_slice(&[0; 8]));
                    } else if text {
                        put_full(out, b"nmhd", 0, 0, |_| {});
                    } else {
                        put_full(out, b"smhd", 0, 0, |out| out.extend_from_slice(&[0; 4]));
                    }
                    put(out, b"dinf", |out| {
                        put_full(out, b"dref", 0, 0, |out| {
                            out.extend_from_slice(&1_u32.to_be_bytes());
                            put_full(out, b"url ", 0, 1, |_| {});
                        });
                    });
                    put(out, b"stbl", |out| {
                        put_full(out, b"stsd", 0, 0, |out| {
                            out.extend_from_slice(&1_u32.to_be_bytes());
                            out.extend_from_slice(&entry);
                        });
                        let stts = runs(timing.durations.iter().copied());
                        put_full(out, b"stts", 0, 0, |out| {
                            out.extend_from_slice(&(stts.len() as u32).to_be_bytes());
                            for (count, delta) in &stts {
                                out.extend_from_slice(&count.to_be_bytes());
                                out.extend_from_slice(&(*delta as u32).to_be_bytes());
                            }
                        });
                        if timing.offsets.iter().any(|o| *o != 0) {
                            let ctts = runs(timing.offsets.iter().copied());
                            let version = u8::from(timing.offsets.iter().any(|o| *o < 0));
                            put_full(out, b"ctts", version, 0, |out| {
                                out.extend_from_slice(&(ctts.len() as u32).to_be_bytes());
                                for (count, offset) in &ctts {
                                    out.extend_from_slice(&count.to_be_bytes());
                                    out.extend_from_slice(&(*offset as i32).to_be_bytes());
                                }
                            });
                        }
                        if video.is_some() && track.samples.iter().any(|s| !s.sync) {
                            let syncs: Vec<u32> = track
                                .samples
                                .iter()
                                .enumerate()
                                .filter(|(_, s)| s.sync)
                                .map(|(i, _)| i as u32 + 1)
                                .collect();
                            put_full(out, b"stss", 0, 0, |out| {
                                out.extend_from_slice(&(syncs.len() as u32).to_be_bytes());
                                for number in syncs {
                                    out.extend_from_slice(&number.to_be_bytes());
                                }
                            });
                        }
                        let stsc = runs(track.chunks.iter().map(|(_, count)| *count));
                        put_full(out, b"stsc", 0, 0, |out| {
                            out.extend_from_slice(&(stsc.len() as u32).to_be_bytes());
                            let mut first = 1_u32;
                            for (chunks, per) in &stsc {
                                out.extend_from_slice(&first.to_be_bytes());
                                out.extend_from_slice(&per.to_be_bytes());
                                out.extend_from_slice(&1_u32.to_be_bytes());
                                first += chunks;
                            }
                        });
                        put_full(out, b"stsz", 0, 0, |out| {
                            out.extend_from_slice(&0_u32.to_be_bytes());
                            out.extend_from_slice(&(track.samples.len() as u32).to_be_bytes());
                            for sample in &track.samples {
                                out.extend_from_slice(&sample.size.to_be_bytes());
                            }
                        });
                        put_full(out, if co64 { b"co64" } else { b"stco" }, 0, 0, |out| {
                            out.extend_from_slice(&(track.chunks.len() as u32).to_be_bytes());
                            for (offset, _) in &track.chunks {
                                let offset = offset + shift;
                                if co64 {
                                    out.extend_from_slice(&offset.to_be_bytes());
                                } else {
                                    out.extend_from_slice(&(offset as u32).to_be_bytes());
                                }
                            }
                        });
                    });
                });
            });
        });
        Ok(track_duration)
    }

    fn moov(&self, shift: u64, co64: bool) -> Result<Vec<u8>, CodecError> {
        let movie_timescale = self
            .tracks
            .iter()
            .find(|t| t.stream.video().is_some())
            .or(self.tracks.first())
            .map_or(1000, |t| t.timescale);
        let movie = Timebase {
            num: 1,
            den: movie_timescale,
        };
        let mut traks = Vec::new();
        let mut duration = 0_u64;
        for index in 0..self.tracks.len() {
            duration = duration.max(self.trak(&mut traks, index, movie, shift, co64)?);
        }
        let mut out = Vec::new();
        put(&mut out, b"moov", |out| {
            let version = u8::from(duration > u64::from(u32::MAX));
            put_full(out, b"mvhd", version, 0, |out| {
                out.extend_from_slice(if version == 1 { &[0; 16] } else { &[0; 8] });
                out.extend_from_slice(&movie_timescale.to_be_bytes());
                if version == 1 {
                    out.extend_from_slice(&duration.to_be_bytes());
                } else {
                    out.extend_from_slice(&(duration as u32).to_be_bytes());
                }
                out.extend_from_slice(&0x0001_0000_u32.to_be_bytes());
                out.extend_from_slice(&[1, 0]);
                out.extend_from_slice(&[0; 10]);
                for value in matrix(Rotation::None, 0, 0) {
                    out.extend_from_slice(&value.to_be_bytes());
                }
                out.extend_from_slice(&[0; 24]);
                out.extend_from_slice(&(self.tracks.len() as u32 + 1).to_be_bytes());
            });
            out.extend_from_slice(&traks);
            write_udta(out, &self.metadata, &self.chapters, self.quicktime);
            if self.quicktime {
                write_quicktime_meta(out, &self.metadata);
            }
        });
        Ok(out)
    }
}

fn shift_forward(sink: &mut dyn MuxSink, start: u64, end: u64, by: u64) -> std::io::Result<()> {
    let mut cursor = end;
    while cursor > start {
        let from = cursor.saturating_sub(COPY_BLOCK as u64).max(start);
        let mut chunk = vec![0; ((cursor - from) as usize).min(COPY_BLOCK)];
        sink.seek(SeekFrom::Start(from))?;
        sink.read_exact(&mut chunk)?;
        sink.seek(SeekFrom::Start(from + by))?;
        sink.write_all(&chunk)?;
        cursor = from;
    }
    Ok(())
}

impl Muxer for BmffMuxer {
    fn caps(&self) -> &MuxerCaps {
        &self.caps
    }

    fn begin(&mut self, sink: &mut dyn MuxSink, output: &ContainerInfo) -> Result<(), CodecError> {
        self.tracks = output
            .streams
            .iter()
            .map(|stream| {
                let retimed = Retimed::new(stream);
                let mut stream = stream.clone();
                if let Some(retimed) = &retimed {
                    stream.timebase = retimed.target();
                }
                let Timebase { num, den } = stream.timebase;
                TrackOut {
                    stream,
                    timescale: den,
                    scale: i64::from(num),
                    samples: Vec::new(),
                    chunks: Vec::new(),
                    bytes: 0,
                    first_keyframe: None,
                    retimed,
                }
            })
            .collect();
        if self.tracks.iter().any(|t| {
            !matches!(
                t.stream.detail,
                StreamDetail::Video(_) | StreamDetail::Audio(_)
            ) && !(t.stream.detail == StreamDetail::Subtitle && t.stream.codec == Codec::TimedText)
        }) {
            return Err(unsupported(
                "only video, audio and timed text streams can be written".to_string(),
            ));
        }
        self.chapters = output.chapters.clone();
        self.metadata = output.metadata.clone();
        let ftyp = self.ftyp();
        sink.write_all(&ftyp)?;
        self.mdat_start = ftyp.len() as u64;
        sink.write_all(&[0, 0, 0, 1])?;
        sink.write_all(b"mdat")?;
        sink.write_all(&[0; 8])?;
        self.position = self.mdat_start + MDAT_HEADER;
        Ok(())
    }

    fn write_packet(&mut self, sink: &mut dyn MuxSink, packet: &Packet) -> Result<(), CodecError> {
        let size = u32::try_from(packet.data.len())
            .map_err(|_| unsupported("a packet is larger than 4 GiB".to_string()))?;
        let track = &mut self.tracks[packet.stream];
        if self.last_stream == Some(packet.stream) {
            if let Some((_, count)) = track.chunks.last_mut() {
                *count += 1;
            }
        } else {
            track.chunks.push((self.position, 1));
            self.last_stream = Some(packet.stream);
        }
        let wants_head = matches!(track.stream.codec, Codec::Vp9 | Codec::Ac3 | Codec::Eac3);
        if packet.keyframe && track.first_keyframe.is_none() && wants_head {
            track.first_keyframe = Some(packet.data[..packet.data.len().min(64)].to_vec());
        }
        let pts = packet
            .pts
            .or(packet.dts)
            .ok_or_else(|| unsupported("a packet has no timestamp".to_string()))?;
        let (pts, dts, duration) = match &mut track.retimed {
            Some(retimed) => {
                let (start, samples) = retimed.place(pts, &packet.data);
                (start, Some(start), samples)
            }
            None => (pts, packet.dts, packet.duration),
        };
        track.samples.push(SampleOut {
            size,
            pts,
            dts,
            duration,
            sync: packet.keyframe,
        });
        track.bytes += u64::from(size);
        sink.write_all(&packet.data)?;
        self.position += u64::from(size);
        Ok(())
    }

    fn finish(&mut self, sink: &mut dyn MuxSink) -> Result<(), CodecError> {
        let probe = self.moov(0, false)?;
        let co64 = self.position + probe.len() as u64 > u64::from(u32::MAX);
        let size = self.moov(0, co64)?.len() as u64;
        let moov = self.moov(size, co64)?;
        sink.flush()?;
        shift_forward(sink, self.mdat_start, self.position, size)?;
        sink.seek(SeekFrom::Start(self.mdat_start))?;
        sink.write_all(&moov)?;
        sink.seek(SeekFrom::Start(self.mdat_start + size + 8))?;
        sink.write_all(&(self.position - self.mdat_start).to_be_bytes())?;
        sink.seek(SeekFrom::End(0))?;
        Ok(())
    }

    fn working_set_bytes(&self) -> usize {
        COPY_BLOCK
            + self
                .tracks
                .iter()
                .map(|t| t.samples.capacity() * SAMPLE_BYTES + t.chunks.capacity() * 16)
                .sum::<usize>()
    }
}
