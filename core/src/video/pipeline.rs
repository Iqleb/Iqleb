use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;

use super::error::{CodecError, Refusal, StructureLimit, TimestampFault, VideoError};
use super::limits::VideoLimits;
use super::notes::{Damage, Dropped, VideoNote};
use super::packet::Packet;
use super::plan::{self, MuxerCaps, VideoOptions};
use super::position_captions;
use super::queue::PacketQueue;
use super::stream::{ContainerInfo, StreamKind};
use super::timestamp::MICROS_PER_SECOND;
use crate::cancel::{self, ConversionCancellation};
use crate::convert::resources::{memory_share, reserve_disk};
use crate::convert::{
    output_len, preflight_output_directory, resolves_to_same_file, OnExisting, TempOutput,
};
use crate::detail::Detail;
use crate::IqlebError;

pub trait MuxSink: Read + Write + Seek {}

impl<T: Read + Write + Seek> MuxSink for T {}

struct Staging(BufWriter<std::fs::File>);

impl Read for Staging {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.0.flush()?;
        self.0.get_mut().read(buf)
    }
}

impl Write for Staging {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}

impl Seek for Staging {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.0.seek(pos)
    }
}

pub trait Demuxer {
    fn info(&self) -> &ContainerInfo;
    fn next_packet(&mut self) -> Result<Option<Packet>, CodecError>;
    fn working_set_bytes(&self) -> usize;

    fn damage(&self) -> Damage {
        Damage::default()
    }
}

pub trait Muxer {
    fn caps(&self) -> &MuxerCaps;
    fn begin(&mut self, sink: &mut dyn MuxSink, output: &ContainerInfo) -> Result<(), CodecError>;
    fn write_packet(&mut self, sink: &mut dyn MuxSink, packet: &Packet) -> Result<(), CodecError>;
    fn finish(&mut self, sink: &mut dyn MuxSink) -> Result<(), CodecError>;
    fn working_set_bytes(&self) -> usize;
}

pub trait DiskSpace {
    fn available(&self, directory: &Path) -> Option<u64>;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct UnknownDiskSpace;

impl DiskSpace for UnknownDiskSpace {
    fn available(&self, _directory: &Path) -> Option<u64> {
        None
    }
}

#[derive(Clone, Copy)]
pub struct VideoRequest<'a> {
    pub input: &'a Path,
    pub output: &'a Path,
    pub options: &'a VideoOptions,
    pub limits: &'a VideoLimits,
    pub on_existing: OnExisting,
    pub cancellation: &'a ConversionCancellation,
    pub disk: &'a dyn DiskSpace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoProgress {
    pub presented_micros: u64,
    pub total_micros: Option<u64>,
}

impl VideoProgress {
    pub fn fraction(&self) -> Option<f64> {
        self.total_micros
            .filter(|total| *total > 0)
            .map(|total| (self.presented_micros as f64 / total as f64).min(1.0))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct VideoReport {
    pub input_bytes: u64,
    pub output_bytes: u64,
    pub packets_in: u64,
    pub packets_copied: u64,
    pub copied_streams: Vec<StreamKind>,
    pub dropped: Dropped,
    pub presented_micros: u64,
    pub notes: Vec<VideoNote>,
    pub peak_memory_bytes: usize,
}

pub fn planned_output_bytes(input_bytes: u64) -> u64 {
    input_bytes
        .saturating_add(input_bytes / 16)
        .saturating_add(1 << 20)
}

struct Ledger {
    budget: usize,
    peak: usize,
}

impl Ledger {
    fn charge(&mut self, path: &Path, bytes: usize) -> Result<(), Refusal> {
        crate::peak_memory::charge(&mut self.peak, self.budget, bytes, || Refusal::Memory {
            path: path.display().to_string(),
            bytes,
            budget: self.budget,
        })
    }
}

struct Reporter {
    total: Option<u64>,
    step: u64,
    last: u64,
}

impl Reporter {
    fn new(total: Option<u64>) -> Self {
        Self {
            total,
            step: total.map_or(MICROS_PER_SECOND, |total| (total / 100).max(1)),
            last: 0,
        }
    }

    fn snapshot(&self, presented_micros: u64) -> VideoProgress {
        VideoProgress {
            presented_micros,
            total_micros: self.total,
        }
    }

    fn update(&mut self, presented: u64, report: &mut impl FnMut(VideoProgress)) {
        let bucket = presented / self.step;
        if bucket != self.last {
            self.last = bucket;
            report(self.snapshot(presented));
        }
    }
}

pub fn read_failure(input: &Path, error: CodecError) -> VideoError {
    let path = input.display().to_string();
    match error {
        CodecError::Io(error) => IqlebError::io(input, error).into(),
        CodecError::Limit(StructureLimit::Elements(limit)) => {
            Refusal::Elements { path, limit }.into()
        }
        CodecError::Limit(StructureLimit::Depth(limit)) => Refusal::Nesting { path, limit }.into(),
        CodecError::Limit(StructureLimit::Streams(limit)) => {
            Refusal::Streams { path, limit }.into()
        }
        CodecError::Limit(StructureLimit::PacketBytes(bytes)) => Refusal::PacketBytes {
            path,
            bytes,
            limit: bytes,
        }
        .into(),
        CodecError::Protected(scheme) => Refusal::Protected { path, scheme }.into(),
        CodecError::Limit(StructureLimit::Memory { bytes, budget }) => Refusal::Memory {
            path,
            bytes,
            budget,
        }
        .into(),
        CodecError::NoProgram => Refusal::NoProgram { path }.into(),
        CodecError::Container(container) => Refusal::ContainerUnsupported {
            path,
            container,
            writing: false,
        }
        .into(),
        CodecError::Damaged(message) | CodecError::Unsupported(message) => {
            IqlebError::read_ours(input, message, Detail::media_refused).into()
        }
    }
}

fn stage_failure(output: &Path, error: std::io::Error) -> IqlebError {
    IqlebError::write_foreign(output, error)
}

pub(super) fn encode_failure(output: &Path, error: CodecError) -> IqlebError {
    match error {
        CodecError::Io(error) => stage_failure(output, error),
        other => IqlebError::write_ours_message(output, other.to_string(), Detail::media_refused),
    }
}

pub fn convert_video<D: Demuxer, M: Muxer>(
    request: &VideoRequest<'_>,
    demuxer: &mut D,
    muxer: &mut M,
    mut progress: impl FnMut(VideoProgress),
) -> Result<VideoReport, VideoError> {
    convert_video_into(request, demuxer, muxer, &mut progress)
}

fn convert_video_into<D: Demuxer, M: Muxer>(
    request: &VideoRequest<'_>,
    demuxer: &mut D,
    muxer: &mut M,
    mut progress: &mut dyn FnMut(VideoProgress),
) -> Result<VideoReport, VideoError> {
    let VideoRequest {
        input,
        output,
        options,
        limits,
        on_existing,
        cancellation,
        disk,
    } = *request;
    let input_text = input.display().to_string();
    if resolves_to_same_file(input, output) {
        return Err(IqlebError::OutputIsInput { path: input_text }.into());
    }
    let mut info = demuxer.info().clone();
    limits.check_declared(input, &info)?;
    if options.strip_metadata && muxer.caps().timed_text {
        position_captions::set_aside(input, &mut info, limits, cancellation)?;
    }
    let mut plan = plan::build(input, output, &info, muxer.caps(), options)?;
    let input_bytes = std::fs::metadata(input)
        .map_err(|e| IqlebError::io(input, e))?
        .len();
    let planned = planned_output_bytes(input_bytes);
    if planned > limits.max_output_bytes {
        return Err(Refusal::OutputBytes {
            path: input_text,
            bytes: planned,
            limit: limits.max_output_bytes,
        }
        .into());
    }
    let mut ledger = Ledger {
        budget: limits.memory_bytes.unwrap_or_else(memory_share),
        peak: 0,
    };
    let working = |queue: &PacketQueue, held: usize, demuxer: &D, muxer: &M| {
        queue.bytes() + held + demuxer.working_set_bytes() + muxer.working_set_bytes()
    };
    let mut queue = PacketQueue::new(
        plan.output.streams.iter().map(|s| s.timebase).collect(),
        limits.queue_packets,
        limits.queue_bytes,
    );
    ledger.charge(input, working(&queue, 0, demuxer, muxer))?;

    preflight_output_directory(output)?;
    let directory = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let (available, _hold) =
        reserve_disk(input, planned, cancellation, || disk.available(directory))?;
    if let Some(available) = available.filter(|free| *free < planned) {
        return Err(Refusal::DiskSpace {
            path: input_text,
            output: output.display().to_string(),
            needed: planned,
            available,
        }
        .into());
    }
    let mut reporter = Reporter::new(info.duration_micros);
    progress(reporter.snapshot(0));
    cancellation.checkpoint(input, cancel::DECODE)?;

    let temp = TempOutput::reserve(output).map_err(|e| IqlebError::write_error(output, e))?;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(temp.path())
        .map_err(|e| stage_failure(output, e))?;
    let mut sink = Staging(BufWriter::new(file));
    muxer
        .begin(&mut sink, &plan.output)
        .map_err(|e| encode_failure(output, e))?;

    let mut packets_in = 0_u64;
    let mut packets_copied = 0_u64;
    let mut written = 0_u64;
    let mut presented = 0_u64;
    let mut last_decode: Vec<Option<i64>> = plan.output.streams.iter().map(|_| None).collect();
    let mut finished = false;
    loop {
        while !finished && !queue.has_every_stream() && !queue.is_full() {
            cancellation.checkpoint(input, cancel::DECODE)?;
            let Some(mut packet) = demuxer.next_packet().map_err(|e| read_failure(input, e))?
            else {
                finished = true;
                break;
            };
            packets_in += 1;
            limits.check_packet(&input_text, packets_in, packet.data.len())?;
            let Some(slot) = plan.map.get(packet.stream) else {
                return Err(IqlebError::read_detail(
                    input,
                    Detail::media_refused("a packet names a stream the container did not declare"),
                )
                .into());
            };
            let Some(out) = *slot else {
                continue;
            };
            let fault = match (packet.pts, packet.dts) {
                (None, None) => Some(TimestampFault::Missing),
                (Some(pts), Some(dts)) if pts < dts => Some(TimestampFault::PresentedBeforeDecoded),
                _ => packet
                    .dts
                    .filter(|time| last_decode[out].is_some_and(|last| *time < last))
                    .map(|_| TimestampFault::Backwards),
            };
            if let Some(fault) = fault {
                return Err(Refusal::Timestamps {
                    path: input_text,
                    stream: packet.stream,
                    fault,
                }
                .into());
            }
            if packet.dts.is_some() {
                last_decode[out] = packet.dts;
            }
            let timebase = plan.output.streams[out].timebase;
            if let Some(end) = packet.presentation_end_micros(timebase) {
                presented = presented.max(u64::try_from(end).unwrap_or(0));
                limits.check_duration(&input_text, presented)?;
            }
            packet.stream = out;
            let held = packet.data.len();
            queue.push(packet).map_err(|_| {
                IqlebError::read_detail(input, Detail::media_refused("the packet queue overflowed"))
            })?;
            ledger.charge(input, working(&queue, held, demuxer, muxer))?;
        }
        let Some(packet) = queue.pop() else {
            break;
        };
        cancellation.checkpoint(output, cancel::ENCODE)?;
        written = written.saturating_add(packet.data.len() as u64);
        if written > limits.max_output_bytes {
            return Err(Refusal::OutputBytes {
                path: input_text,
                bytes: written,
                limit: limits.max_output_bytes,
            }
            .into());
        }
        muxer
            .write_packet(&mut sink, &packet)
            .map_err(|e| encode_failure(output, e))?;
        packets_copied += 1;
        reporter.update(presented, &mut progress);
    }
    if packets_copied == 0 {
        return Err(IqlebError::EmptyInput {
            path: input_text,
            detail: Detail::None,
        }
        .into());
    }
    let damage = demuxer.damage();
    if damage.total() > 0 {
        plan.notes.push(VideoNote::StreamDamage { damage });
        if options.fail_on_loss {
            return Err(Refusal::FidelityLoss {
                output: output.display().to_string(),
                kinds: VideoNote::StreamDamage { damage }.code().to_string(),
            }
            .into());
        }
    }
    muxer
        .finish(&mut sink)
        .map_err(|e| encode_failure(output, e))?;
    sink.flush().map_err(|e| stage_failure(output, e))?;
    drop(sink);

    cancellation.checkpoint(output, cancel::COMMIT)?;
    temp.commit_with(output, on_existing)?;
    progress(reporter.snapshot(presented));

    Ok(VideoReport {
        input_bytes,
        output_bytes: output_len(output)?,
        packets_in,
        packets_copied,
        copied_streams: plan.output.streams.iter().map(|s| s.kind()).collect(),
        dropped: plan.dropped,
        presented_micros: presented,
        notes: plan.notes,
        peak_memory_bytes: ledger.peak,
    })
}

#[cfg(test)]
mod tests;
