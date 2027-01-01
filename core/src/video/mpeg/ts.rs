use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::path::Path;

use iqleb_formats::transport_stream_layout;

use super::kinds::{classify, language, skipped_view, Class};
use super::pes::{self, has_header};
use super::psi::{parse_pat, parse_pmt, HeldMaps, Pmt, Section, Sections};
use super::session::Session;
use super::source::{read_tail, Source};
use super::track::Pes;
use crate::video::error::{CodecError, StructureLimit};
use crate::video::limits::VideoLimits;
use crate::video::notes::Damage;
use crate::video::packet::Packet;
use crate::video::pipeline::Demuxer;
use crate::video::stream::ContainerInfo;

const HEAD_BYTES: usize = 4096;
const PACKET: usize = 188;
const SYNC: u8 = 0x47;
const EXTRA_PROBE_BYTES: u64 = 2 << 20;
const MIN_BITRATE: u64 = 100_000;

struct Assembly {
    stream: usize,
    buffer: Vec<u8>,
    started: bool,
    random_access: bool,
    expected: Option<usize>,
}

enum PidKind {
    Pat,
    Pmt,
    Stream(Assembly),
}

pub struct TsDemuxer {
    source: Source,
    limits: VideoLimits,
    prefix: usize,
    stride: usize,
    pids: HashMap<u16, PidKind>,
    counters: HashMap<u16, u8>,
    sections: HashMap<u16, Sections>,
    program: Option<u16>,
    awaiting: HashSet<u16>,
    held: Box<HeldMaps>,
    layout: Vec<(u8, u16)>,
    session: Session,
    resynced: u64,
    streams_known: bool,
    ended: bool,
    info: ContainerInfo,
}

impl TsDemuxer {
    pub fn open(path: &Path, limits: &VideoLimits) -> Result<Self, CodecError> {
        let file = File::open(path)?;
        let size = file.metadata()?.len();
        let mut head = Vec::with_capacity(HEAD_BYTES);
        File::open(path)?
            .take(HEAD_BYTES as u64)
            .read_to_end(&mut head)?;
        let (prefix, stride) = transport_stream_layout(&head).ok_or_else(|| {
            CodecError::Damaged("the file has no transport stream packet sync".to_string())
        })?;
        let mut demuxer = Self {
            source: Source::new(file),
            limits: *limits,
            prefix,
            stride,
            pids: HashMap::from([(0, PidKind::Pat)]),
            counters: HashMap::new(),
            sections: HashMap::new(),
            program: None,
            awaiting: HashSet::new(),
            held: Box::default(),
            layout: Vec::new(),
            session: Session::new(limits),
            resynced: 0,
            streams_known: false,
            ended: false,
            info: ContainerInfo::default(),
        };
        demuxer.probe()?;
        let duration = demuxer.duration(&mut File::open(path)?, size);
        demuxer.info = ContainerInfo {
            container: "mpeg-ts".to_string(),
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
            if !self.streams_known {
                continue;
            }
            if self.session.all_ready() && self.awaiting.is_empty() {
                break;
            }
            if self.session.video_ready() {
                let until = *extra_until.get_or_insert(self.source.consumed() + EXTRA_PROBE_BYTES);
                if self.source.consumed() >= until {
                    break;
                }
            }
        }
        if !self.streams_known {
            return Err(CodecError::NoProgram);
        }
        if self.session.has_video() && !self.session.video_ready() {
            return Err(CodecError::Damaged(
                "no readable video picture was found at the start of the video stream".to_string(),
            ));
        }
        self.session.start();
        Ok(())
    }

    fn duration(&mut self, file: &mut File, size: u64) -> Option<u64> {
        let (start, tail) = read_tail(file, size).ok()?;
        let phase = (self.stride - (start % self.stride as u64) as usize) % self.stride;
        let selected: Vec<u16> = self
            .pids
            .iter()
            .filter_map(|(pid, kind)| match kind {
                PidKind::Stream(assembly)
                    if self.session.tracks[assembly.stream].is_video()
                        || self.session.tracks[assembly.stream].is_audio() =>
                {
                    Some(*pid)
                }
                _ => None,
            })
            .collect();
        let mut last = None;
        let mut offset = phase;
        while offset + self.prefix + PACKET <= tail.len() {
            let packet = &tail[offset + self.prefix..offset + self.prefix + PACKET];
            offset += self.stride;
            if packet[0] != SYNC || packet[1] & 0x40 == 0 {
                continue;
            }
            let pid = (u16::from(packet[1] & 0x1F) << 8) | u16::from(packet[2]);
            if !selected.contains(&pid) || (packet[3] >> 4) & 1 == 0 {
                continue;
            }
            let mut at = 4;
            if (packet[3] >> 5) & 1 == 1 {
                at += 1 + usize::from(packet[4]);
            }
            let Some(payload) = packet.get(at..) else {
                continue;
            };
            if payload.len() < 14 || payload[..3] != [0, 0, 1] || !has_header(payload[3]) {
                continue;
            }
            let Some(header) = pes::mpeg2_header(&payload[6..]) else {
                continue;
            };
            if let Some(pts) = header.pts {
                last = Some(pts);
            }
        }
        let first = self.session.base_ticks().rem_euclid(1 << 33) as u64;
        let last = last?;
        let ticks = (last + (1 << 33) - first) % (1 << 33);
        let bound = size.saturating_mul(8) * 90_000 / MIN_BITRATE;
        (ticks <= bound).then(|| ticks * 1_000_000 / 90_000)
    }

    fn finish(&mut self) -> Result<(), CodecError> {
        self.ended = true;
        let streams: Vec<u16> = self.pids.keys().copied().collect();
        for pid in streams {
            self.flush(pid)?;
        }
        self.session.finish()
    }

    fn flush(&mut self, pid: u16) -> Result<(), CodecError> {
        let Some(PidKind::Stream(assembly)) = self.pids.get_mut(&pid) else {
            return Ok(());
        };
        if !assembly.started {
            return Ok(());
        }
        assembly.started = false;
        let buffer = std::mem::take(&mut assembly.buffer);
        let stream = assembly.stream;
        let random_access = assembly.random_access;
        assembly.expected = None;
        if buffer.len() < 9 || buffer[..3] != [0, 0, 1] {
            self.session.damage.bad_packets += 1;
            return Ok(());
        }
        if !has_header(buffer[3]) {
            return Ok(());
        }
        let Some(header) = pes::mpeg2_header(&buffer[6..]) else {
            self.session.damage.bad_packets += 1;
            return Ok(());
        };
        if header.scrambled {
            return Err(CodecError::Protected(
                "broadcast conditional-access scrambling",
            ));
        }
        let start = 6 + header.payload_start;
        let Some(payload) = buffer.get(start..) else {
            self.session.damage.bad_packets += 1;
            return Ok(());
        };
        self.session.feed(
            stream,
            &Pes {
                pts: header.pts,
                dts: header.dts,
                data: payload.to_vec(),
                random_access,
            },
        )
    }

    fn pump(&mut self) -> Result<bool, CodecError> {
        loop {
            if !self.source.ensure(self.stride)? {
                self.session.damage.bad_packets += u64::from(self.source.discard_cut_end());
                return Ok(false);
            }
            if self.source.data()[self.prefix] == SYNC {
                break;
            }
            self.resync()?;
        }
        let packet: [u8; PACKET] = self.source.data()[self.prefix..self.prefix + PACKET]
            .try_into()
            .expect("a full packet is buffered");
        self.source.consume(self.stride);
        self.packet(&packet)?;
        Ok(true)
    }

    fn resync(&mut self) -> Result<(), CodecError> {
        self.session.damage.bad_packets += 1;
        let need = self.stride * 3 + self.prefix;
        loop {
            let have = self.source.ensure(need + 4096)?;
            let data = self.source.data();
            if data.is_empty() {
                return Ok(());
            }
            let last = if have {
                data.len() - need
            } else {
                data.len().saturating_sub(self.prefix + 1)
            };
            let aligned = |at: usize| {
                data.get(at + self.prefix) == Some(&SYNC)
                    && (1..3).all(|k| {
                        data.get(at + self.prefix + k * self.stride)
                            .is_none_or(|byte| *byte == SYNC)
                    })
            };
            let skip = match (1..=last).find(|&at| aligned(at)) {
                Some(at) => {
                    self.charge(at as u64)?;
                    self.source.consume(at);
                    return Ok(());
                }
                None if have => last.max(1),
                None => data.len(),
            };
            self.charge(skip as u64)?;
            self.source.consume(skip);
            if !have {
                return Ok(());
            }
        }
    }

    fn charge(&mut self, bytes: u64) -> Result<(), CodecError> {
        self.resynced += bytes;
        if self.resynced > self.limits.max_resync_bytes {
            return Err(CodecError::Damaged(
                "the transport stream lost packet sync and did not recover".to_string(),
            ));
        }
        Ok(())
    }

    fn packet(&mut self, packet: &[u8; PACKET]) -> Result<(), CodecError> {
        if packet[1] & 0x80 != 0 {
            self.session.damage.bad_packets += 1;
            return Ok(());
        }
        let unit_start = packet[1] & 0x40 != 0;
        let pid = (u16::from(packet[1] & 0x1F) << 8) | u16::from(packet[2]);
        if pid == 0x1FFF {
            return Ok(());
        }
        let scrambling = packet[3] >> 6;
        let adaptation = (packet[3] >> 4) & 3;
        let counter = packet[3] & 0xF;
        let mut at = 4;
        let mut random_access = false;
        let mut discontinuity = false;
        if adaptation & 2 != 0 {
            let length = usize::from(packet[4]);
            if length > 0 && length < PACKET - 5 {
                discontinuity = packet[5] & 0x80 != 0;
                random_access = packet[5] & 0x40 != 0;
            }
            at = 5 + length;
        }
        if adaptation & 1 == 0 || at >= PACKET {
            return Ok(());
        }
        if !self.pids.contains_key(&pid) {
            return Ok(());
        }
        match self.counters.insert(pid, counter) {
            Some(last) if !discontinuity => {
                if counter == last {
                    return Ok(());
                }
                if counter != (last + 1) & 0xF {
                    self.session.damage.continuity_errors += 1;
                }
            }
            _ => {}
        }
        let payload = &packet[at..];
        let is_stream = matches!(self.pids.get(&pid), Some(PidKind::Stream(_)));
        if scrambling != 0 && is_stream {
            return Err(CodecError::Protected(
                "broadcast conditional-access scrambling",
            ));
        }
        if is_stream {
            return self.stream_payload(pid, unit_start, random_access, payload);
        }
        for section in self
            .sections
            .entry(pid)
            .or_default()
            .push(unit_start, payload)
        {
            match section {
                Section::Damaged => self.session.damage.bad_packets += 1,
                Section::Complete(section) => self.table(pid, &section)?,
            }
        }
        Ok(())
    }

    fn table(&mut self, pid: u16, section: &[u8]) -> Result<(), CodecError> {
        match self.pids.get(&pid) {
            Some(PidKind::Pat) if self.program.is_none() => {
                let entries: Vec<(u16, u16)> = parse_pat(section)
                    .into_iter()
                    .filter(|(number, _)| *number != 0)
                    .collect();
                let Some(&(number, _)) = entries.first() else {
                    return Ok(());
                };
                self.program = Some(number);
                for (_, pmt_pid) in entries {
                    if let std::collections::hash_map::Entry::Vacant(slot) =
                        self.pids.entry(pmt_pid)
                    {
                        slot.insert(PidKind::Pmt);
                        self.awaiting.insert(pmt_pid);
                    }
                }
            }
            Some(PidKind::Pmt) => {
                let Some(pmt) = parse_pmt(section) else {
                    self.session.damage.bad_packets += 1;
                    return Ok(());
                };
                self.awaiting.remove(&pid);
                if Some(pmt.program) == self.program {
                    self.chosen_table(pmt)?;
                } else if self.streams_known {
                    self.leave_out(&pmt)?;
                } else {
                    self.held.keep(pmt, self.limits.max_streams);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn chosen_table(&mut self, pmt: Pmt) -> Result<(), CodecError> {
        let layout: Vec<(u8, u16)> = pmt
            .streams
            .iter()
            .map(|stream| (stream.stream_type, stream.pid))
            .collect();
        if self.streams_known {
            if layout != self.layout {
                self.session.damage.table_changes += 1;
                self.layout = layout;
            }
            return Ok(());
        }
        if pmt.streams.len() > self.limits.max_streams {
            return Err(CodecError::Limit(StructureLimit::Streams(
                self.limits.max_streams,
            )));
        }
        for stream in &pmt.streams {
            if self.pids.contains_key(&stream.pid) {
                continue;
            }
            let language = language(stream);
            let index = match classify(stream) {
                Class::Es(kind) => self.session.add(kind, language)?,
                Class::Skip(kind, name) => self.session.add_skipped(kind, &name, language)?,
            };
            self.pids.insert(
                stream.pid,
                PidKind::Stream(Assembly {
                    stream: index,
                    buffer: Vec::new(),
                    started: false,
                    random_access: false,
                    expected: None,
                }),
            );
        }
        self.layout = layout;
        self.streams_known = true;
        for held in std::mem::take(&mut self.held.maps) {
            self.leave_out(&held)?;
        }
        Ok(())
    }

    fn leave_out(&mut self, pmt: &Pmt) -> Result<(), CodecError> {
        for stream in &pmt.streams {
            if self.session.tracks.len() >= self.limits.max_streams {
                break;
            }
            let (kind, name) = skipped_view(stream);
            self.session.add_skipped(kind, &name, language(stream))?;
        }
        Ok(())
    }

    fn stream_payload(
        &mut self,
        pid: u16,
        unit_start: bool,
        random_access: bool,
        payload: &[u8],
    ) -> Result<(), CodecError> {
        if unit_start {
            self.flush(pid)?;
        }
        let held: usize = self
            .pids
            .values()
            .map(|kind| match kind {
                PidKind::Stream(assembly) => assembly.buffer.len(),
                _ => 0,
            })
            .sum::<usize>()
            + self.session.buffered();
        if held > self.limits.max_packet_bytes {
            return Err(CodecError::Limit(StructureLimit::PacketBytes(held)));
        }
        let Some(PidKind::Stream(assembly)) = self.pids.get_mut(&pid) else {
            return Ok(());
        };
        let skipped = self.session.tracks[assembly.stream].is_skipped();
        if skipped {
            return Ok(());
        }
        if unit_start {
            assembly.started = true;
            assembly.random_access = random_access;
            assembly.buffer.clear();
            assembly.expected = None;
        } else if !assembly.started {
            return Ok(());
        }
        assembly.buffer.extend_from_slice(payload);
        if unit_start && assembly.buffer.len() >= 6 && assembly.buffer[..3] == [0, 0, 1] {
            let length = usize::from(u16::from_be_bytes([assembly.buffer[4], assembly.buffer[5]]));
            if length != 0 {
                assembly.expected = Some(length + 6);
            }
        }
        if assembly
            .expected
            .is_some_and(|total| assembly.buffer.len() >= total)
        {
            let total = assembly.expected.unwrap_or(0);
            assembly.buffer.truncate(total);
            self.flush(pid)?;
        }
        Ok(())
    }
}

impl Demuxer for TsDemuxer {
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
        self.session.buffered()
            + self.source.buffered()
            + self
                .pids
                .values()
                .map(|kind| match kind {
                    PidKind::Stream(assembly) => assembly.buffer.len(),
                    _ => 0,
                })
                .sum::<usize>()
    }

    fn damage(&self) -> Damage {
        self.session.damage
    }
}
