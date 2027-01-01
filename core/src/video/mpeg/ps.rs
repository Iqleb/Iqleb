use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use super::pes::{self, has_header};
use super::session::Session;
use super::source::{read_tail, Source};
use super::track::{EsKind, Pes};
use crate::video::error::CodecError;
use crate::video::limits::VideoLimits;
use crate::video::notes::Damage;
use crate::video::packet::Packet;
use crate::video::pipeline::Demuxer;
use crate::video::stream::{ContainerInfo, StreamKind};

const EXTRA_PROBE_BYTES: u64 = 4 << 20;
const MIN_BITRATE: u64 = 100_000;
const PACK: u8 = 0xBA;

pub struct PsDemuxer {
    source: Source,
    limits: VideoLimits,
    session: Session,
    streams: HashMap<(u8, u8), Option<usize>>,
    map: HashMap<u8, u8>,
    resynced: u64,
    started: bool,
    ended: bool,
    saw_pes: bool,
    info: ContainerInfo,
}

pub(super) fn detect(head: &[u8]) -> bool {
    head.starts_with(&[0, 0, 1, PACK])
}

impl PsDemuxer {
    pub fn open(path: &Path, limits: &VideoLimits) -> Result<Self, CodecError> {
        let file = File::open(path)?;
        let size = file.metadata()?.len();
        let mut head = Vec::with_capacity(4);
        File::open(path)?.take(4).read_to_end(&mut head)?;
        if !detect(&head) {
            return Err(CodecError::Damaged(
                "the file does not begin with a program stream pack header".to_string(),
            ));
        }
        let mut demuxer = Self {
            source: Source::new(file),
            limits: *limits,
            session: Session::new(limits),
            streams: HashMap::new(),
            map: HashMap::new(),
            resynced: 0,
            started: false,
            ended: false,
            saw_pes: false,
            info: ContainerInfo::default(),
        };
        demuxer.probe()?;
        let duration = demuxer.duration(&mut File::open(path)?, size);
        demuxer.info = ContainerInfo {
            container: "mpeg-ps".to_string(),
            streams: demuxer.session.infos(),
            duration_micros: duration,
            ..ContainerInfo::default()
        };
        Ok(demuxer)
    }

    fn probe(&mut self) -> Result<(), CodecError> {
        let mut extra_until: Option<u64> = None;
        loop {
            if !self.pump()? {
                self.finish()?;
                break;
            }
            if self.source.consumed() > self.limits.max_probe_bytes {
                break;
            }
            if self.session.video_ready() {
                if self.session.all_ready() && self.session.has_audio() {
                    break;
                }
                let until = *extra_until.get_or_insert(self.source.consumed() + EXTRA_PROBE_BYTES);
                if self.source.consumed() >= until {
                    break;
                }
            }
        }
        if !self.saw_pes {
            return Err(CodecError::NoProgram);
        }
        if self.session.has_video() && !self.session.video_ready() {
            return Err(CodecError::Damaged(
                "no readable video picture was found at the start of the video stream".to_string(),
            ));
        }
        self.started = true;
        self.session.start();
        Ok(())
    }

    fn duration(&mut self, file: &mut File, size: u64) -> Option<u64> {
        let (_, tail) = read_tail(file, size).ok()?;
        let mut last = None;
        let mut index = 0;
        while index + 20 <= tail.len() {
            if tail[index..index + 3] == [0, 0, 1] && matches!(tail[index + 3], 0xC0..=0xEF | 0xBD)
            {
                let length = usize::from(u16::from_be_bytes([tail[index + 4], tail[index + 5]]));
                let body = &tail[index + 6..];
                let header = if body[0] >> 6 == 2 {
                    pes::mpeg2_header(body)
                } else {
                    pes::mpeg1_header(body)
                };
                if let Some(pts) = header.and_then(|header| header.pts) {
                    last = Some(pts);
                }
                index += 6 + length.max(1);
                continue;
            }
            index += 1;
        }
        let first = self.session.base_ticks().rem_euclid(1 << 33) as u64;
        let last = last?;
        let ticks = (last + (1 << 33) - first) % (1 << 33);
        let bound = size.saturating_mul(8) * 90_000 / MIN_BITRATE;
        (ticks <= bound).then(|| ticks * 1_000_000 / 90_000)
    }

    fn finish(&mut self) -> Result<(), CodecError> {
        self.ended = true;
        self.session.finish()
    }

    fn charge(&mut self, bytes: u64) -> Result<(), CodecError> {
        self.resynced += bytes;
        if self.resynced > self.limits.max_resync_bytes {
            return Err(CodecError::Damaged(
                "the program stream lost its start codes and did not recover".to_string(),
            ));
        }
        Ok(())
    }

    fn end_of_file(&mut self) -> Result<bool, CodecError> {
        self.session.damage.bad_packets += u64::from(self.source.discard_cut_end());
        Ok(false)
    }

    fn pump(&mut self) -> Result<bool, CodecError> {
        if !self.source.ensure(4)? {
            return self.end_of_file();
        }
        let data = self.source.data();
        if data[..3] != [0, 0, 1] {
            self.session.damage.bad_packets += 1;
            loop {
                self.source.ensure(4 + 4096)?;
                let data = self.source.data();
                if data.len() < 4 {
                    let rest = data.len();
                    self.charge(rest as u64)?;
                    self.source.consume(rest);
                    return Ok(false);
                }
                let found = data
                    .windows(3)
                    .position(|window| window == [0, 0, 1])
                    .filter(|at| at + 4 <= data.len());
                let skip = found.unwrap_or(data.len() - 3);
                self.charge(skip as u64)?;
                self.source.consume(skip);
                if found.is_some() {
                    break;
                }
            }
        }
        let code = self.source.data()[3];
        match code {
            PACK => {
                let mpeg1 = self.source.ensure(12)? && self.source.data()[4] >> 4 == 2;
                if !mpeg1 && !self.source.ensure(14)? {
                    return self.end_of_file();
                }
                let data = self.source.data();
                let length = if data[4] >> 6 == 1 {
                    14 + usize::from(data[13] & 7)
                } else if mpeg1 {
                    12
                } else {
                    self.session.damage.bad_packets += 1;
                    4
                };
                if !self.source.ensure(length)? {
                    return self.end_of_file();
                }
                self.source.consume(length);
            }
            0xB9 => self.source.consume(4),
            0xBB..=0xFF => {
                if !self.source.ensure(6)? {
                    return self.end_of_file();
                }
                let length = usize::from(u16::from_be_bytes([
                    self.source.data()[4],
                    self.source.data()[5],
                ]));
                if !self.source.ensure(6 + length)? {
                    return self.end_of_file();
                }
                let packet = self.source.data()[..6 + length].to_vec();
                self.source.consume(6 + length);
                self.packet(code, &packet[6..])?;
            }
            _ => self.source.consume(4),
        }
        Ok(true)
    }

    fn packet(&mut self, code: u8, body: &[u8]) -> Result<(), CodecError> {
        if code == 0xBC {
            self.stream_map(body);
            return Ok(());
        }
        if !matches!(code, 0xC0..=0xEF | 0xBD) || !has_header(code) || body.is_empty() {
            return Ok(());
        }
        let header = if body[0] >> 6 == 2 {
            pes::mpeg2_header(body)
        } else {
            pes::mpeg1_header(body)
        };
        let Some(header) = header else {
            self.session.damage.bad_packets += 1;
            return Ok(());
        };
        if header.scrambled {
            return Err(CodecError::Protected("DVD CSS"));
        }
        let Some(payload) = body.get(header.payload_start..) else {
            self.session.damage.bad_packets += 1;
            return Ok(());
        };
        self.saw_pes = true;
        let (key, kind, payload) = self.identify(code, payload);
        let slot = match self.streams.get(&key) {
            Some(slot) => *slot,
            None if self.started => None,
            None => {
                let index = match kind {
                    Kind::Es(kind) => self.session.add(kind, None)?,
                    Kind::Skip(kind, name) => self.session.add_skipped(kind, &name, None)?,
                };
                self.streams.insert(key, Some(index));
                Some(index)
            }
        };
        if let Some(index) = slot {
            self.session.feed(
                index,
                &Pes {
                    pts: header.pts,
                    dts: header.dts,
                    data: payload.to_vec(),
                    random_access: false,
                },
            )?;
        }
        Ok(())
    }

    fn stream_map(&mut self, body: &[u8]) {
        let Some(info_length) = body
            .get(2..4)
            .map(|b| usize::from(u16::from_be_bytes([b[0], b[1]])))
        else {
            return;
        };
        let Some(map_length) = body
            .get(4 + info_length..6 + info_length)
            .map(|b| usize::from(u16::from_be_bytes([b[0], b[1]])))
        else {
            return;
        };
        let mut at = 6 + info_length;
        let end = (at + map_length).min(body.len());
        while at + 4 <= end {
            let length = usize::from(u16::from_be_bytes([body[at + 2], body[at + 3]]));
            self.map.insert(body[at + 1], body[at]);
            at += 4 + length;
        }
    }

    fn identify<'a>(&self, code: u8, payload: &'a [u8]) -> ((u8, u8), Kind, &'a [u8]) {
        let mapped = self.map.get(&code).copied();
        match code {
            0xE0..=0xEF => {
                let kind = match mapped {
                    Some(0x1B) => EsKind::Avc,
                    Some(0x24) => EsKind::Hevc,
                    _ => EsKind::Mpeg2Video,
                };
                ((code, 0), Kind::Es(kind), payload)
            }
            0xC0..=0xDF => {
                let kind = match mapped {
                    Some(0x0F) => EsKind::AacAdts,
                    Some(0x11) => EsKind::AacLatm,
                    _ => EsKind::MpegAudio,
                };
                ((code, 0), Kind::Es(kind), payload)
            }
            _ => match payload.first().copied() {
                Some(id @ 0x80..=0x87) => (
                    (code, id),
                    Kind::Es(EsKind::Ac3),
                    payload.get(4..).unwrap_or(&[]),
                ),
                Some(id @ 0x88..=0x8F) => ((code, id), skip(StreamKind::Audio, "DTS"), payload),
                Some(id @ 0xA0..=0xA7) => ((code, id), skip(StreamKind::Audio, "LPCM"), payload),
                Some(id @ 0x20..=0x3F) => (
                    (code, id),
                    skip(StreamKind::Subtitle, "DVD subpictures"),
                    payload,
                ),
                Some(0x0B) if payload.get(1) == Some(&0x77) => {
                    ((code, 0), Kind::Es(EsKind::Ac3), payload)
                }
                Some(id) => ((code, id), skip(StreamKind::Data, "private data"), payload),
                None => ((code, 0), skip(StreamKind::Data, "private data"), payload),
            },
        }
    }
}

enum Kind {
    Es(EsKind),
    Skip(StreamKind, String),
}

fn skip(kind: StreamKind, name: &str) -> Kind {
    Kind::Skip(kind, name.to_string())
}

impl Demuxer for PsDemuxer {
    fn info(&self) -> &ContainerInfo {
        &self.info
    }

    fn next_packet(&mut self) -> Result<Option<Packet>, CodecError> {
        loop {
            if let Some(packet) = self.session.pop() {
                return Ok(Some(packet));
            }
            if self.ended {
                return Ok(None);
            }
            if !self.pump()? {
                self.finish()?;
            }
        }
    }

    fn working_set_bytes(&self) -> usize {
        self.session.buffered() + self.source.buffered()
    }

    fn damage(&self) -> Damage {
        self.session.damage
    }
}
