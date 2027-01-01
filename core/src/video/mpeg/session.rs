use std::collections::VecDeque;

use super::track::{EsKind, Pes, Track, TICKS};
use crate::video::error::{CodecError, StructureLimit};
use crate::video::limits::VideoLimits;
use crate::video::notes::Damage;
use crate::video::packet::Packet;
use crate::video::stream::{StreamInfo, StreamKind};
use crate::video::timestamp::rescale;

pub(super) struct Session {
    limits: VideoLimits,
    pub tracks: Vec<Track>,
    pending: VecDeque<Packet>,
    pending_bytes: usize,
    pub damage: Damage,
    base: i64,
}

const PIECE_BYTES: usize = 1 << 20;

fn held_bytes(packet: &Packet) -> usize {
    std::mem::size_of::<Packet>().saturating_add(packet.data.len())
}

impl Session {
    pub(super) fn new(limits: &VideoLimits) -> Self {
        Self {
            limits: *limits,
            tracks: Vec::new(),
            pending: VecDeque::new(),
            pending_bytes: 0,
            damage: Damage::default(),
            base: 0,
        }
    }

    pub(super) fn add(
        &mut self,
        kind: EsKind,
        language: Option<String>,
    ) -> Result<usize, CodecError> {
        let index = self.next_index()?;
        self.tracks.push(Track::new(index, kind, language));
        Ok(index)
    }

    pub(super) fn add_skipped(
        &mut self,
        kind: StreamKind,
        name: &str,
        language: Option<String>,
    ) -> Result<usize, CodecError> {
        let index = self.next_index()?;
        self.tracks
            .push(Track::skipped(index, kind, name.to_string(), language));
        Ok(index)
    }

    fn next_index(&self) -> Result<usize, CodecError> {
        if self.tracks.len() >= self.limits.max_streams {
            return Err(CodecError::Limit(StructureLimit::Streams(
                self.limits.max_streams,
            )));
        }
        Ok(self.tracks.len())
    }

    pub(super) fn buffered(&self) -> usize {
        self.pending_bytes + self.tracks.iter().map(Track::buffered).sum::<usize>()
    }

    pub(super) fn feed(&mut self, stream: usize, pes: &Pes) -> Result<(), CodecError> {
        let track = &mut self.tracks[stream];
        if track.is_skipped() {
            return Ok(());
        }
        track.mark(pes);
        for piece in pes.data.chunks(PIECE_BYTES) {
            let before = self.pending.len();
            self.tracks[stream].feed(piece, &mut self.damage, &mut self.pending)?;
            self.account(before);
            self.check_memory()?;
        }
        Ok(())
    }

    pub(super) fn finish(&mut self) -> Result<(), CodecError> {
        let before = self.pending.len();
        for track in &mut self.tracks {
            track.finish(&mut self.damage, &mut self.pending)?;
        }
        self.account(before);
        Ok(())
    }

    fn account(&mut self, before: usize) {
        self.pending_bytes += self
            .pending
            .iter()
            .skip(before)
            .map(held_bytes)
            .sum::<usize>();
    }

    pub(super) fn check_memory(&self) -> Result<(), CodecError> {
        let held = self.buffered();
        if held > self.limits.max_packet_bytes {
            return Err(CodecError::Limit(StructureLimit::PacketBytes(held)));
        }
        Ok(())
    }

    fn first_of(&self, video: bool) -> Option<&Track> {
        self.tracks.iter().find(|track| {
            if video {
                track.is_video()
            } else {
                track.is_audio()
            }
        })
    }

    pub(super) fn has_audio(&self) -> bool {
        self.first_of(false).is_some()
    }

    pub(super) fn all_ready(&self) -> bool {
        self.tracks
            .iter()
            .all(|track| track.ready() || !(track.is_video() || track.is_audio()))
    }

    pub(super) fn has_video(&self) -> bool {
        self.first_of(true).is_some()
    }

    pub(super) fn video_ready(&self) -> bool {
        self.first_of(true).is_some_and(Track::ready)
    }

    pub(super) fn start(&mut self) {
        let firsts = [self.first_of(true), self.first_of(false)];
        let base = firsts
            .into_iter()
            .flatten()
            .filter_map(Track::first_decode)
            .min();
        self.base = base.unwrap_or(0);
        for track in &mut self.tracks {
            track.freeze();
        }
    }

    pub(super) fn base_ticks(&self) -> i64 {
        self.base
    }

    pub(super) fn infos(&self) -> Vec<StreamInfo> {
        self.tracks.iter().map(Track::info).collect()
    }

    pub(super) fn pop(&mut self) -> Option<Packet> {
        let mut packet = self.pending.pop_front()?;
        self.pending_bytes = self.pending_bytes.saturating_sub(held_bytes(&packet));
        let timebase = self.tracks[packet.stream].timebase();
        let shift = rescale(self.base, TICKS, timebase);
        packet.pts = packet.pts.map(|time| time - shift);
        packet.dts = packet.dts.map(|time| time - shift);
        Some(packet)
    }
}

#[cfg(test)]
mod tests;
