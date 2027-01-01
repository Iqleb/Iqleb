use std::path::Path;

use crate::cancel::ConversionCancellation;
use crate::format::{InputFormat, OutputFormat};
use crate::note::{split_notes, Note};
use crate::progress::Progress;
use crate::video::{
    self, Container, ContainerInfo, SystemDiskSpace, VideoLimits, VideoNote, VideoOptions,
    VideoProgress, VideoRequest,
};
use crate::IqlebError;

use super::{check_output_compression, ConvertOptions, ConvertReport, OnExisting};

pub(crate) fn target_container(format: OutputFormat) -> Option<Container> {
    Container::for_output(format)
}

fn source_container(format: InputFormat) -> Option<Container> {
    match format {
        InputFormat::Mp4 => Some(Container::Mp4),
        InputFormat::Mov => Some(Container::Mov),
        InputFormat::Mkv => Some(Container::Mkv),
        InputFormat::Webm => Some(Container::WebM),
        InputFormat::ThreeGp => Some(Container::ThreeGp),
        InputFormat::ThreeG2 => Some(Container::ThreeG2),
        InputFormat::M4v => Some(Container::M4v),
        InputFormat::Mpegts => Some(Container::MpegTs),
        InputFormat::Mpegps => Some(Container::MpegPs),
        _ => None,
    }
}

pub(super) fn brand_note(format: InputFormat, found: &ContainerInfo) -> Option<VideoNote> {
    source_container(format)
        .zip(Container::parse(&found.container))
        .filter(|(declared, actual)| declared != actual)
        .map(|(declared, actual)| VideoNote::BrandFound {
            declared: declared.label().to_string(),
            found: actual.label().to_string(),
            brand: found.brand.clone(),
        })
}

pub(super) fn progress_of(snapshot: VideoProgress, input_bytes: u64) -> Progress {
    Progress {
        rows: 0,
        bytes_read: Some(
            snapshot
                .fraction()
                .map_or(0, |fraction| (fraction * input_bytes as f64) as u64),
        ),
        total_bytes: input_bytes,
        total_rows: None,
    }
}

pub(super) fn convert_video_file(
    input: &Path,
    output: &Path,
    format: InputFormat,
    options: &ConvertOptions,
    on_existing: OnExisting,
    cancellation: &ConversionCancellation,
    mut progress: impl FnMut(Progress),
) -> Result<ConvertReport, IqlebError> {
    let unsupported = || IqlebError::UnsupportedConversion {
        from: format,
        to: options.to,
    };
    let target = target_container(options.to).ok_or_else(unsupported)?;
    check_output_compression(output, options.to)?;
    let input_bytes = std::fs::metadata(input)
        .map_err(|e| IqlebError::io(input, e))?
        .len();
    let limits = VideoLimits::default();
    let mut demuxer = video::open_demuxer(input, &limits)
        .map_err(|e| IqlebError::from(video::read_failure(input, e)))?;
    let info = video::Demuxer::info(&demuxer);
    video::check_remux(input, &info.container, options.to)?;
    let brand_note = brand_note(format, info);
    let mut muxer = video::muxer_for(target).ok_or_else(unsupported)?;
    let request = VideoRequest {
        input,
        output,
        options: &VideoOptions {
            fail_on_loss: options.fail_on_loss,
            selection: options.video,
            strip_metadata: options.image.strip_metadata(),
        },
        limits: &limits,
        on_existing,
        cancellation,
        disk: &SystemDiskSpace,
    };
    let report = video::convert_video(&request, &mut demuxer, &mut muxer, |snapshot| {
        progress(progress_of(snapshot, input_bytes));
    })?;
    let notes = brand_note
        .iter()
        .chain(&report.notes)
        .map(|note| Note::new(note.sentence(), note.detail()));
    let (notes, note_details) = split_notes(notes);
    Ok(ConvertReport {
        sheets: Vec::new(),
        rows: 0,
        input_bytes: report.input_bytes,
        output_bytes: report.output_bytes,
        notes,
        note_details,
        document: None,
        verification: None,
        image: None,
    })
}
