use std::fmt;
use std::path::Path;

use super::container::Container;
use super::error::{CodecError, Refusal, VideoError};
use super::limits::VideoLimits;
use super::matroska::check_edit_lists;
use super::pipeline::{encode_failure, planned_output_bytes, read_failure, Demuxer, DiskSpace};
use super::plan::{self, describe, MuxerCaps, PlanDescription, VideoOptions};
use super::position_captions;
use super::route::open_demuxer;
use crate::format::{allowed_outputs, InputFormat, OutputFormat};
use crate::read::guard::human_bytes;
use crate::{ConversionCancellation, IqlebError};

pub const LARGE_FILE_BYTES: u64 = 4 << 30;
pub const LOW_DISK_HEADROOM: u64 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoWarning {
    LargeFile { bytes: u64 },
    LowDisk { needed: u64, available: u64 },
}

impl VideoWarning {
    pub fn code(&self) -> &'static str {
        match self {
            Self::LargeFile { .. } => "video-large-file",
            Self::LowDisk { .. } => "video-low-disk",
        }
    }
}

impl fmt::Display for VideoWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LargeFile { bytes } => write!(
                f,
                "This file is {}; copying it takes a while.",
                human_bytes(*bytes)
            ),
            Self::LowDisk { needed, available } => write!(
                f,
                "The output needs about {} and only {} is free where it will be written.",
                human_bytes(*needed),
                human_bytes(*available)
            ),
        }
    }
}

pub fn warnings(input_bytes: u64, output: &Path, disk: &dyn DiskSpace) -> Vec<VideoWarning> {
    let mut found = Vec::new();
    if input_bytes >= LARGE_FILE_BYTES {
        found.push(VideoWarning::LargeFile { bytes: input_bytes });
    }
    let needed = planned_output_bytes(input_bytes);
    let directory = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    if let Some(available) = disk
        .available(directory)
        .filter(|free| *free < needed.saturating_mul(LOW_DISK_HEADROOM))
    {
        found.push(VideoWarning::LowDisk { needed, available });
    }
    found
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoPreview {
    pub description: PlanDescription,
    pub warnings: Vec<VideoWarning>,
}

pub(crate) fn check_remux(input: &Path, source: &str, to: OutputFormat) -> Result<(), IqlebError> {
    let from = match Container::parse(source) {
        Some(Container::MpegTs) => Some(InputFormat::Mpegts),
        Some(Container::MpegPs) => Some(InputFormat::Mpegps),
        other => other.and_then(|container| InputFormat::from_extension(container.name())),
    }
    .ok_or_else(|| {
        read_failure(
            input,
            CodecError::Unsupported(format!("unknown video container '{source}'")),
        )
    })?;
    if !allowed_outputs(from).contains(&to) {
        return Err(IqlebError::UnsupportedConversion { from, to });
    }
    Ok(())
}

pub fn preview(
    input: &Path,
    output: &Path,
    target: Container,
    options: &VideoOptions,
    disk: &dyn DiskSpace,
) -> Result<VideoPreview, IqlebError> {
    preview_inner(input, output, target, options, disk, None)
}

pub fn preview_remux(
    input: &Path,
    output: &Path,
    target: Container,
    options: &VideoOptions,
    disk: &dyn DiskSpace,
) -> Result<VideoPreview, IqlebError> {
    let to = OutputFormat::from_extension(target.name()).ok_or_else(|| {
        VideoError::from(Refusal::ContainerUnsupported {
            path: output.display().to_string(),
            container: target,
            writing: true,
        })
    })?;
    preview_inner(input, output, target, options, disk, Some(to))
}

fn preview_inner(
    input: &Path,
    output: &Path,
    target: Container,
    options: &VideoOptions,
    disk: &dyn DiskSpace,
    route: Option<OutputFormat>,
) -> Result<VideoPreview, IqlebError> {
    let limits = VideoLimits::default();
    let mut info = open_demuxer(input, &limits)
        .map_err(|error| IqlebError::from(read_failure(input, error)))?
        .info()
        .clone();
    if let Some(to) = route {
        check_remux(input, &info.container, to)?;
    }
    if options.strip_metadata && target.carries_timed_text() {
        let cancellation = ConversionCancellation::new();
        position_captions::set_aside(input, &mut info, &limits, &cancellation)?;
    }
    let caps = MuxerCaps::for_container(target);
    if matches!(target, Container::Mkv | Container::WebM) {
        if let Ok(plan) = plan::build(input, output, &info, &caps, options) {
            check_edit_lists(&plan.output.streams)
                .map_err(|error| encode_failure(output, error))?;
        }
    }
    let input_bytes = std::fs::metadata(input)
        .map_err(|error| IqlebError::io(input, error))?
        .len();
    Ok(VideoPreview {
        description: describe(input, output, &info, &caps, options),
        warnings: warnings(input_bytes, output, disk),
    })
}
