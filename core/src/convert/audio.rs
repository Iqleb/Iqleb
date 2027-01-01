use std::path::Path;

use crate::audio::{self, AudioLimits, AudioProgress, AudioRequest, CodecError};
use crate::cancel::ConversionCancellation;
use crate::format::{allowed_outputs, InputFormat, OutputFormat};
use crate::note::Note;
use crate::progress::Progress;
use crate::{Detail, IqlebError};

use super::entry::plain_report;
use super::{check_output_compression, ConvertOptions, ConvertReport, OnExisting};

fn open_failure(input: &Path, error: CodecError) -> IqlebError {
    match error {
        CodecError::Io(error) => IqlebError::io(input, error),
        CodecError::Refused(refusal) => audio::AudioError::Refused(refusal).into(),
        CodecError::Damaged(message) | CodecError::Unsupported(message) => {
            IqlebError::read_ours(input, message, Detail::media_refused)
        }
    }
}

fn is_aifc(input: &Path) -> bool {
    input
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("aifc"))
}

pub fn audio_self_conversion(
    input: &Path,
    format: InputFormat,
    to: OutputFormat,
    audio: &audio::AudioOptions,
) -> Option<IqlebError> {
    let reencodes =
        audio.sample_rate.is_some() || audio.channels.is_some() || audio.quality.is_some();
    let refused = match (format, to) {
        (InputFormat::Wav, OutputFormat::Wav) => !reencodes,
        (InputFormat::Aiff, OutputFormat::Aiff) => !reencodes && !is_aifc(input),
        (InputFormat::Flac, OutputFormat::Flac) => !reencodes && audio.flac_level.is_none(),
        (InputFormat::M4a, OutputFormat::M4a) => !reencodes,
        _ => false,
    };
    refused.then_some(IqlebError::UnsupportedConversion { from: format, to })
}

fn progress_of(snapshot: AudioProgress, input_bytes: u64) -> Progress {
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

pub(super) fn convert_audio_file(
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
    if !allowed_outputs(format).contains(&options.to) {
        return Err(unsupported());
    }
    check_output_compression(output, options.to)?;
    if let Some(error) = audio_self_conversion(input, format, options.to, &options.audio) {
        return Err(error);
    }
    let input_bytes = std::fs::metadata(input)
        .map_err(|e| IqlebError::io(input, e))?
        .len();
    let mut decoder = audio::open_decoder(format, input).map_err(|e| open_failure(input, e))?;
    let mut encoder = audio::encoder(options.to, &options.audio).ok_or_else(unsupported)?;
    let audio_options = audio::AudioOptions {
        fail_on_loss: options.fail_on_loss,
        ..options.audio
    };
    let request = AudioRequest {
        input,
        output,
        options: &audio_options,
        limits: &AudioLimits::default(),
        on_existing,
        cancellation,
    };
    let report = audio::convert_audio(&request, &mut decoder, &mut encoder, |snapshot| {
        progress(progress_of(snapshot, input_bytes));
    })?;
    let notes = report
        .notes
        .iter()
        .map(|note| Note::new(note.text(), note.detail()));
    Ok(plain_report(report.input_bytes, report.output_bytes, notes))
}
