use std::fs::File;
use std::io::{BufReader, ErrorKind, Read, Seek, SeekFrom};
use std::path::Path;

use super::super::alac::{alac_layout, format_of, pack_samples, AlacFrames};
use super::super::bytes::{damaged, unsupported, Bytes};
use super::super::error::CodecError;
use super::super::metadata::AudioTags;
use super::super::pcm::{PcmChunk, PcmSpec, CHUNK_SAMPLES};
use super::super::pipeline::PcmDecoder;
use super::super::stream::{CodecInfo, StreamInfo};
use super::boxes::{child, children, full_box, path, sized, top_level};
use super::codec::sample_entry;
use super::tags::{read_tags, Gapless};
use crate::iso_bmff::tables::{
    chunk_offsets, edit_list, sample_sizes, sample_to_chunk, time_to_sample, TableFault,
};

const MAX_MOOV_BYTES: u64 = 32 << 20;
const PACKET_SLACK: usize = 1024;
const MAX_PACKET_BYTES: usize = (1 << 16) * 8 * 4 + PACKET_SLACK;
const MAX_ENTRIES: u32 = (MAX_MOOV_BYTES / 4) as u32;
const MAX_RUNS: usize = (MAX_MOOV_BYTES / 12) as usize;
const MAX_CHUNK_BYTES: usize = CHUNK_SAMPLES * 4;

#[cfg(test)]
thread_local! {
    static STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

struct Table {
    offsets: Vec<u64>,
    runs: Vec<(u64, u32)>,
    sizes: Vec<u32>,
    fixed: Option<u32>,
    count: u64,
    next: u64,
    chunk: usize,
    run: usize,
    in_chunk: u32,
    cursor: u64,
}

impl Table {
    fn bytes(&self) -> usize {
        self.offsets.len() * 8 + self.runs.len() * 12 + self.sizes.len() * 4
    }

    fn next_packet(&mut self) -> Result<Option<(u64, u32)>, CodecError> {
        if self.next >= self.count {
            return Ok(None);
        }
        loop {
            let chunk = self.offsets.get(self.chunk).copied().ok_or_else(|| {
                damaged("the sample-to-chunk table covers fewer packets than the track holds")
            })?;
            while self
                .runs
                .get(self.run + 1)
                .is_some_and(|(first, _)| *first <= self.chunk as u64 + 1)
            {
                self.run += 1;
            }
            let per_chunk = self.runs.get(self.run).map_or(0, |(_, count)| *count);
            if self.in_chunk == 0 {
                self.cursor = chunk;
            }
            if self.in_chunk < per_chunk {
                break;
            }
            self.chunk += 1;
            self.in_chunk = 0;
        }
        let size = match self.fixed {
            Some(size) => size,
            None => self.sizes[self.next as usize],
        };
        let at = self.cursor;
        self.cursor = self.cursor.saturating_add(u64::from(size));
        self.in_chunk += 1;
        self.next += 1;
        Ok(Some((at, size)))
    }
}

struct Track<'a> {
    handler: [u8; 4],
    timescale: u32,
    edits: Vec<(u64, i64)>,
    stbl: Option<&'a [u8]>,
}

pub struct M4aDecoder {
    info: StreamInfo,
    tags: AudioTags,
    file: BufReader<File>,
    len: u64,
    table: Table,
    frames: AlacFrames,
    max_packet: usize,
    depth: u8,
    taken: usize,
    available: usize,
    skip: u64,
    remaining: u64,
    unread: u64,
}

fn table_fault(fault: TableFault) -> CodecError {
    match fault {
        TableFault::NoVersion => damaged("a box is too short for its version"),
        TableFault::NoCount => damaged("a header ends before its declared length"),
        TableFault::Overcount => damaged("a sample table declares more entries than it holds"),
    }
}

fn table(stbl: &[u8]) -> Result<(Table, u64), CodecError> {
    let missing = |name: &str| damaged(format!("the sound track has no {name} box"));
    let (offsets, wide) = match (child(stbl, b"stco")?, child(stbl, b"co64")?) {
        (Some(body), _) => (body, false),
        (None, Some(body)) => (body, true),
        (None, None) => return Err(missing("chunk offset")),
    };
    let (_, found) = chunk_offsets(offsets, wide).map_err(table_fault)?;
    let offsets = found.take(MAX_ENTRIES as usize).collect::<Vec<_>>();

    let (count, found) =
        sample_to_chunk(child(stbl, b"stsc")?.ok_or_else(|| missing("sample-to-chunk"))?)
            .map_err(table_fault)?;
    let mut runs = Vec::with_capacity((count as usize).min(MAX_RUNS));
    for (first, per_chunk, description) in found {
        let first = u64::from(first);
        let after = runs.last().map_or(0, |(previous, _)| *previous);
        if first <= after || (runs.is_empty() && first != 1) || description != 1 {
            return Err(damaged("the sample-to-chunk table is out of order"));
        }
        runs.push((first, per_chunk));
    }

    if child(stbl, b"stz2")?.is_some() {
        return Err(unsupported("compact sample sizes (stz2)"));
    }
    let stsz = child(stbl, b"stsz")?.ok_or_else(|| missing("sample size"))?;
    let stsz = sample_sizes(stsz).map_err(table_fault)?;
    let (fixed, count) = (stsz.fixed, stsz.count);
    let sizes = if fixed == 0 {
        if !stsz.fits() {
            return Err(damaged(
                "a sample table declares more entries than it holds",
            ));
        }
        stsz.sizes().take(MAX_ENTRIES as usize).collect()
    } else {
        Vec::new()
    };

    let (_, found) =
        time_to_sample(child(stbl, b"stts")?.ok_or_else(|| missing("time-to-sample"))?)
            .map_err(table_fault)?;
    let mut duration = 0_u64;
    let mut timed = 0_u64;
    for (samples, delta) in found {
        let samples = u64::from(samples);
        timed = timed.saturating_add(samples);
        duration = duration.saturating_add(samples.saturating_mul(u64::from(delta)));
    }
    if timed != u64::from(count) {
        return Err(damaged(
            "the time-to-sample table and the sample sizes disagree",
        ));
    }

    Ok((
        Table {
            offsets,
            runs,
            sizes,
            fixed: (fixed != 0).then_some(fixed),
            count: u64::from(count),
            next: 0,
            chunk: 0,
            run: 0,
            in_chunk: 0,
            cursor: 0,
        },
        duration,
    ))
}

fn track(trak: &[u8]) -> Result<Track<'_>, CodecError> {
    let handler = path(trak, &[b"mdia", b"hdlr"])?
        .and_then(|body| body.get(8..12))
        .and_then(|kind| kind.try_into().ok())
        .unwrap_or_default();
    let timescale = match path(trak, &[b"mdia", b"mdhd"])? {
        Some(body) => {
            let (version, rest) = full_box(body)?;
            let mut fields = Bytes::new(rest);
            sized(&mut fields, version)?;
            sized(&mut fields, version)?;
            fields.u32_be()?
        }
        None => 0,
    };
    let mut edits = Vec::new();
    if let Some(body) = path(trak, &[b"edts", b"elst"])? {
        let (_, rows) = edit_list(body).map_err(|fault| match fault {
            TableFault::Overcount => damaged("the edit list declares more entries than it holds"),
            other => table_fault(other),
        })?;
        edits = rows
            .map(|(duration, media, _, _)| (duration, media))
            .collect();
    }
    Ok(Track {
        handler,
        timescale,
        edits,
        stbl: path(trak, &[b"mdia", b"minf", b"stbl"])?,
    })
}

fn rescale(value: u64, to: u32, from: u32) -> u64 {
    if to == from || from == 0 {
        return value;
    }
    u64::try_from(u128::from(value) * u128::from(to) / u128::from(from)).unwrap_or(u64::MAX)
}

fn trim(
    track: &Track<'_>,
    movie_timescale: u32,
    rate: u32,
    total: u64,
    gapless: Option<Gapless>,
) -> Result<(u64, u64), CodecError> {
    let edits: Vec<_> = track
        .edits
        .iter()
        .filter(|(duration, media)| !(*duration == 0 && *media == -1))
        .collect();
    let (skip, length) = match edits.as_slice() {
        [] => gapless.map_or((0, total), |gapless| (gapless.priming, gapless.length)),
        [(duration, media)] if *media >= 0 => {
            let skip = rescale(*media as u64, rate, track.timescale);
            let length = match *duration {
                0 => total,
                duration => rescale(duration, rate, movie_timescale),
            };
            match gapless {
                Some(gapless) if skip == 0 && length >= total.saturating_sub(skip) => {
                    (gapless.priming, gapless.length)
                }
                _ => (skip, length),
            }
        }
        [(_, -1), ..] => {
            return Err(unsupported(
                "an edit list that delays the start of the audio",
            ))
        }
        many => {
            return Err(unsupported(format!(
                "an edit list with {} segments",
                many.len()
            )))
        }
    };
    let skip = skip.min(total);
    Ok((skip, length.min(total - skip)))
}

pub fn open_m4a(path: &Path) -> Result<M4aDecoder, CodecError> {
    let file = File::open(path)?;
    let len = file.metadata()?.len();
    let mut file = BufReader::new(file);
    let top = top_level(&mut file, len)?;
    if top.iter().any(|found| &found.kind == b"moof") {
        return Err(unsupported("a fragmented MP4 file"));
    }
    let moov = top
        .iter()
        .find(|found| &found.kind == b"moov")
        .ok_or_else(|| damaged("the file has no moov box"))?;
    if moov.end - moov.body > MAX_MOOV_BYTES {
        return Err(unsupported(format!(
            "a moov box of {} bytes; Iqleb reads up to {MAX_MOOV_BYTES}",
            moov.end - moov.body
        )));
    }
    file.seek(SeekFrom::Start(moov.body))?;
    let mut body = vec![0; ((moov.end - moov.body) as usize).min(MAX_MOOV_BYTES as usize)];
    file.read_exact(&mut body)?;

    let movie_timescale = match child(&body, b"mvhd")? {
        Some(mvhd) => {
            let (version, rest) = full_box(mvhd)?;
            let mut fields = Bytes::new(rest);
            sized(&mut fields, version)?;
            sized(&mut fields, version)?;
            fields.u32_be()?
        }
        None => 0,
    };
    let tracks = children(&body)?
        .into_iter()
        .filter(|(kind, _)| kind == b"trak")
        .map(|(_, trak)| track(trak))
        .collect::<Result<Vec<_>, _>>()?;
    if tracks.iter().any(|track| &track.handler == b"vide") {
        return Err(unsupported(
            "an MP4 file with a video track; only audio-only M4A files convert",
        ));
    }
    let sound: Vec<_> = tracks
        .iter()
        .filter(|track| &track.handler == b"soun")
        .collect();
    let sound = match sound.as_slice() {
        [] => return Err(damaged("the file has no sound track")),
        [one] => *one,
        many => {
            return Err(unsupported(format!(
                "an M4A file with {} sound tracks; only files with one convert",
                many.len()
            )))
        }
    };
    let stbl = sound
        .stbl
        .ok_or_else(|| damaged("the sound track has no sample table"))?;
    let config = sample_entry(
        child(stbl, b"stsd")?
            .ok_or_else(|| damaged("the sound track has no sample description"))?,
    )?;
    let (table, duration) = table(stbl)?;
    let (tags, gapless) = read_tags(&body).unwrap_or_default();

    let rate = config.sample_rate;
    let total = rescale(duration, rate, sound.timescale);
    let (skip, length) = trim(sound, movie_timescale, rate, total, gapless)?;
    let spec = PcmSpec {
        sample_rate: rate,
        layout: alac_layout(config.channels),
        format: format_of(config.bit_depth),
    };
    let info = StreamInfo {
        container: "M4A",
        codec: CodecInfo {
            name: "ALAC",
            lossy: false,
        },
        spec,
        total_frames: Some(length),
        bit_depth: Some(u16::from(config.bit_depth)),
        bitrate_bps: (config.avg_bit_rate > 0).then_some(config.avg_bit_rate),
    };
    let max_packet = config.frame_length as usize * usize::from(config.channels) * 4 + PACKET_SLACK;
    Ok(M4aDecoder {
        info,
        tags,
        file,
        len,
        table,
        frames: AlacFrames::new(config),
        max_packet,
        depth: config.bit_depth,
        taken: 0,
        available: 0,
        skip,
        remaining: length,
        unread: len,
    })
}

impl M4aDecoder {
    fn refill(&mut self) -> Result<(), CodecError> {
        let Some((at, size)) = self.table.next_packet()? else {
            return Err(damaged(
                "the file ends before the audio its sample table declares",
            ));
        };
        let size = size as usize;
        if size > self.max_packet {
            return Err(damaged(
                "an ALAC packet is larger than its configuration allows",
            ));
        }
        if at.saturating_add(size as u64) > self.len {
            return Err(damaged("an ALAC packet lies past the end of the file"));
        }
        self.unread = self
            .unread
            .checked_sub(size as u64)
            .ok_or_else(|| damaged("the sample table does not match the file"))?;
        #[cfg(test)]
        STEPS.with(|steps| steps.set(steps.get() + size as u64));
        self.file.seek(SeekFrom::Start(at))?;
        let mut packet = vec![0; size.min(MAX_PACKET_BYTES)];
        self.file.read_exact(&mut packet).map_err(|error| {
            if error.kind() == ErrorKind::UnexpectedEof {
                damaged("an ALAC packet lies past the end of the file")
            } else {
                error.into()
            }
        })?;
        let frames = self.frames.decode(&packet)?;
        let dropped = self.skip.min(frames as u64) as usize;
        self.skip -= dropped as u64;
        self.taken = dropped;
        self.available = frames;
        Ok(())
    }
}

impl PcmDecoder for M4aDecoder {
    fn info(&self) -> &StreamInfo {
        &self.info
    }

    fn tags(&self) -> &AudioTags {
        &self.tags
    }

    fn advance(&mut self) -> Result<bool, CodecError> {
        if self.remaining == 0 || self.taken < self.available {
            return Ok(false);
        }
        self.refill()?;
        Ok(self.taken >= self.available)
    }

    fn next_chunk(&mut self, max_frames: usize) -> Result<Option<PcmChunk>, CodecError> {
        while self.advance()? {}
        if self.remaining == 0 {
            return Ok(None);
        }
        let spec = self.info.spec;
        let channels = spec.channels();
        let frames = (self.available - self.taken)
            .min(max_frames)
            .min(usize::try_from(self.remaining).unwrap_or(usize::MAX));
        let samples =
            &self.frames.samples()[self.taken * channels..(self.taken + frames) * channels];
        let mut data = Vec::with_capacity((frames * spec.frame_bytes()).min(MAX_CHUNK_BYTES));
        pack_samples(self.depth, samples, &mut data);
        self.taken += frames;
        self.remaining -= frames as u64;
        Ok(PcmChunk::new(spec, data))
    }

    fn working_set_bytes(&self) -> usize {
        self.frames.working_set_bytes() + self.max_packet + self.table.bytes()
    }
}

#[cfg(test)]
mod tests;
