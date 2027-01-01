use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;

use super::error::{AudioError, CodecError, Refusal};
use super::limits::AudioLimits;
use super::metadata::{AudioTags, TagReport};
use super::notes::AudioNote;
use super::options::{AudioOptions, EncoderCaps, Quality};
use super::pcm::{ChannelLayout, PcmChunk, PcmSpec, CHUNK_SAMPLES};
use super::plan;
use super::stream::StreamInfo;
use super::transform::Transform;
use crate::cancel::{self, ConversionCancellation};
use crate::convert::resources::memory_share;
use crate::convert::{
    output_len, preflight_output_directory, resolves_to_same_file, OnExisting, TempOutput,
};
use crate::detail::Detail;
use crate::IqlebError;

pub trait OutputSink: Read + Write + Seek {}

impl<T: Read + Write + Seek> OutputSink for T {}

pub(crate) struct Staging(pub(crate) BufWriter<std::fs::File>);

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

pub trait PcmDecoder {
    fn info(&self) -> &StreamInfo;
    fn tags(&self) -> &AudioTags;
    fn next_chunk(&mut self, max_frames: usize) -> Result<Option<PcmChunk>, CodecError>;
    fn working_set_bytes(&self) -> usize;

    fn advance(&mut self) -> Result<bool, CodecError> {
        Ok(false)
    }

    fn damaged_frames(&self) -> u64 {
        0
    }

    fn end_missing(&self) -> bool {
        false
    }

    fn has_trailing_data(&mut self) -> bool {
        false
    }
}

pub trait PcmEncoder {
    fn caps(&self) -> &EncoderCaps;

    fn held_layout(&self, wanted: ChannelLayout) -> ChannelLayout {
        if wanted.is_six_one_side() {
            ChannelLayout::new(7).unwrap_or(wanted)
        } else {
            wanted
        }
    }

    fn holds_speakers(&self, layout: ChannelLayout) -> bool {
        layout.named_mask().is_none()
    }

    fn begin(
        &mut self,
        sink: &mut dyn OutputSink,
        spec: &PcmSpec,
        quality: Option<Quality>,
        tags: &AudioTags,
    ) -> Result<(), CodecError>;
    fn write(&mut self, sink: &mut dyn OutputSink, chunk: &PcmChunk) -> Result<(), CodecError>;
    fn finish(&mut self, sink: &mut dyn OutputSink) -> Result<(), CodecError>;
    fn working_set_bytes(&self) -> usize;
}

#[derive(Clone, Copy)]
pub struct AudioRequest<'a> {
    pub input: &'a Path,
    pub output: &'a Path,
    pub options: &'a AudioOptions,
    pub limits: &'a AudioLimits,
    pub on_existing: OnExisting,
    pub cancellation: &'a ConversionCancellation,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioProgress {
    pub decoded_frames: u64,
    pub total_frames: Option<u64>,
    pub sample_rate: u32,
}

impl AudioProgress {
    pub fn fraction(&self) -> Option<f64> {
        self.total_frames
            .filter(|total| *total > 0)
            .map(|total| (self.decoded_frames as f64 / total as f64).min(1.0))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioReport {
    pub input_bytes: u64,
    pub output_bytes: u64,
    pub frames_in: u64,
    pub frames_out: u64,
    pub source: PcmSpec,
    pub output: PcmSpec,
    pub notes: Vec<AudioNote>,
    pub tags: TagReport,
    pub peak_memory_bytes: usize,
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
    rate: u32,
    step: u64,
    last: u64,
}

impl Reporter {
    fn new(info: &StreamInfo) -> Self {
        Self {
            total: info.total_frames,
            rate: info.spec.sample_rate,
            step: info
                .total_frames
                .map_or(u64::from(info.spec.sample_rate), |total| {
                    (total / 100).max(1)
                }),
            last: 0,
        }
    }

    fn snapshot(&self, frames: u64) -> AudioProgress {
        AudioProgress {
            decoded_frames: frames,
            total_frames: self.total,
            sample_rate: self.rate,
        }
    }

    fn update(&mut self, frames: u64, report: &mut impl FnMut(AudioProgress)) {
        let bucket = frames / self.step;
        if bucket != self.last {
            self.last = bucket;
            report(self.snapshot(frames));
        }
    }
}

fn frames_per_chunk(source: &PcmSpec, target: &PcmSpec) -> usize {
    let frames = (CHUNK_SAMPLES / source.channels()).max(1);
    let ratio = (f64::from(source.sample_rate) / f64::from(target.sample_rate)).min(1.0);
    ((frames as f64 * ratio) as usize).max(1)
}

fn chunk_bytes(source: &PcmSpec, target: &PcmSpec, frames_in: usize) -> usize {
    let in_samples = frames_in * source.channels();
    if source == target {
        return in_samples * source.format.bytes();
    }
    let out_frames = (frames_in as u128 * u128::from(target.sample_rate))
        .div_ceil(u128::from(source.sample_rate)) as usize
        + 1;
    in_samples * (source.format.bytes() + size_of::<f64>())
        + out_frames * target.channels() * (size_of::<f64>() + target.format.bytes())
}

fn decode_failure(input: &Path, error: CodecError) -> IqlebError {
    match error {
        CodecError::Io(error) => IqlebError::io(input, error),
        CodecError::Refused(refusal) => AudioError::Refused(refusal).into(),
        CodecError::Damaged(message) | CodecError::Unsupported(message) => {
            IqlebError::read_ours(input, message, Detail::media_refused)
        }
    }
}

fn stage_failure(output: &Path, error: std::io::Error) -> IqlebError {
    IqlebError::write_foreign(output, error)
}

fn encode_failure(output: &Path, error: CodecError) -> IqlebError {
    match error {
        CodecError::Io(error) => stage_failure(output, error),
        CodecError::Damaged(message) | CodecError::Unsupported(message) => {
            IqlebError::write_ours_message(output, message, Detail::media_refused)
        }
        CodecError::Refused(refusal) => {
            IqlebError::write_ours_message(output, refusal.to_string(), Detail::media_refused)
        }
    }
}

pub fn convert_audio<D: PcmDecoder, E: PcmEncoder>(
    request: &AudioRequest<'_>,
    decoder: &mut D,
    encoder: &mut E,
    mut progress: impl FnMut(AudioProgress),
) -> Result<AudioReport, AudioError> {
    convert_audio_into(request, decoder, encoder, &mut progress)
}

fn convert_audio_into<D: PcmDecoder, E: PcmEncoder>(
    request: &AudioRequest<'_>,
    decoder: &mut D,
    encoder: &mut E,
    mut progress: &mut dyn FnMut(AudioProgress),
) -> Result<AudioReport, AudioError> {
    let AudioRequest {
        input,
        output,
        options,
        limits,
        on_existing,
        cancellation,
    } = *request;
    let input_text = input.display().to_string();
    if resolves_to_same_file(input, output) {
        return Err(IqlebError::OutputIsInput { path: input_text }.into());
    }
    let info = decoder.info().clone();
    limits.check_declared(input, &info, decoder.tags())?;
    let mut plan = plan::build(output, &info, decoder.tags(), encoder.caps(), options)?;
    plan.target.layout = encoder.held_layout(plan.target.layout);
    if !encoder.holds_speakers(plan.target.layout) {
        plan.notes.push(AudioNote::SpeakersMoved);
    }
    plan.check_losses(output, options)?;
    if let Some(bytes) = plan
        .output_bytes
        .filter(|bytes| *bytes > limits.max_output_bytes)
    {
        return Err(Refusal::OutputBytes {
            path: input_text,
            bytes,
            limit: limits.max_output_bytes,
        }
        .into());
    }

    let mut transform = Transform::new(info.spec, plan.target);
    let chunk_frames = frames_per_chunk(&info.spec, &plan.target);
    let fixed = chunk_bytes(&info.spec, &plan.target, chunk_frames);
    let mut ledger = Ledger {
        budget: limits.memory_bytes.unwrap_or_else(memory_share),
        peak: 0,
    };
    let working = |transform: &Transform, decoder: &D, encoder: &E| {
        fixed + transform.state_bytes() + decoder.working_set_bytes() + encoder.working_set_bytes()
    };
    ledger.charge(input, working(&transform, decoder, encoder))?;

    preflight_output_directory(output)?;
    let input_bytes = std::fs::metadata(input)
        .map_err(|e| IqlebError::io(input, e))?
        .len();
    let mut reporter = Reporter::new(&info);
    progress(reporter.snapshot(0));
    cancellation.checkpoint(input, cancel::DECODE)?;

    let temp = TempOutput::reserve(output).map_err(|e| IqlebError::write_error(output, e))?;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(temp.path())
        .map_err(|e| stage_failure(output, e))?;
    let mut sink = Staging(BufWriter::new(file));
    encoder
        .begin(&mut sink, &plan.target, plan.quality, &plan.tags)
        .map_err(|e| encode_failure(output, e))?;

    let mut frames_in = 0_u64;
    let mut frames_out = 0_u64;
    loop {
        cancellation.checkpoint(input, cancel::DECODE)?;
        while decoder.advance().map_err(|e| decode_failure(input, e))? {
            cancellation.checkpoint(input, cancel::DECODE)?;
        }
        let Some(chunk) = decoder
            .next_chunk(chunk_frames)
            .map_err(|e| decode_failure(input, e))?
        else {
            break;
        };
        if chunk.spec() != info.spec || chunk.frames() == 0 || chunk.frames() > chunk_frames {
            return Err(IqlebError::read_detail(
                input,
                Detail::media_refused(
                    "the decoder returned a chunk that does not match the stream it declared",
                ),
            )
            .into());
        }
        frames_in += chunk.frames() as u64;
        limits.check_extent(&input_text, &info.spec, frames_in)?;
        if let Some(converted) = transform.apply(chunk) {
            cancellation.checkpoint(output, cancel::ENCODE)?;
            frames_out += converted.frames() as u64;
            encoder
                .write(&mut sink, &converted)
                .map_err(|e| encode_failure(output, e))?;
        }
        ledger.charge(input, working(&transform, decoder, encoder))?;
        reporter.update(frames_in, &mut progress);
    }
    if frames_in == 0 {
        return Err(IqlebError::EmptyInput {
            path: input_text,
            detail: Detail::None,
        }
        .into());
    }
    let damaged = decoder.damaged_frames();
    if damaged > 0 {
        let note = AudioNote::FramesSkipped { count: damaged };
        if options.fail_on_loss {
            return Err(Refusal::FidelityLoss {
                output: output.display().to_string(),
                kinds: format!("{}: {damaged}", note.code()),
            }
            .into());
        }
        plan.notes.push(note);
    }
    if decoder.end_missing() {
        if options.fail_on_loss {
            return Err(Refusal::FidelityLoss {
                output: output.display().to_string(),
                kinds: AudioNote::EndMissing.code().to_string(),
            }
            .into());
        }
        plan.notes.push(AudioNote::EndMissing);
    }
    if let Some(converted) = transform.finish() {
        frames_out += converted.frames() as u64;
        encoder
            .write(&mut sink, &converted)
            .map_err(|e| encode_failure(output, e))?;
    }
    encoder
        .finish(&mut sink)
        .map_err(|e| encode_failure(output, e))?;
    sink.flush().map_err(|e| stage_failure(output, e))?;
    drop(sink);

    cancellation.checkpoint(output, cancel::COMMIT)?;
    temp.commit_with(output, on_existing)?;
    progress(reporter.snapshot(frames_in));

    Ok(AudioReport {
        input_bytes,
        output_bytes: output_len(output)?,
        frames_in,
        frames_out,
        source: info.spec,
        output: plan.target,
        notes: plan.notes,
        tags: plan.tag_report,
        peak_memory_bytes: ledger.peak,
    })
}

#[cfg(test)]
mod tests;
