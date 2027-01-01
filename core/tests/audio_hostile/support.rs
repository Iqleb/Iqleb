use std::cell::Cell;
use std::path::Path;

use iqleb_core::{ConversionCancellation, ConvertReport, IqlebError, OutputFormat};

pub use crate::audio_formats::support::*;
use crate::common::unqueued::convert_with_cancellation;

pub struct Outcome {
    pub result: Result<ConvertReport, IqlebError>,
    pub left: Vec<String>,
    pub output: Option<Vec<u8>>,
}

pub fn extension(format: OutputFormat) -> &'static str {
    match format {
        OutputFormat::Wav => "wav",
        OutputFormat::Aiff => "aiff",
        OutputFormat::Flac => "flac",
        OutputFormat::Caf => "caf",
        OutputFormat::Au => "au",
        other => panic!("{other:?} is not an audio output"),
    }
}

pub fn convert_bytes(bytes: &[u8], input_extension: &str, to: OutputFormat) -> Outcome {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(format!("in.{input_extension}"));
    std::fs::write(&input, bytes).unwrap();
    let output = dir.path().join(format!("out.{}", extension(to)));
    let result = run(&input, &output, to);
    Outcome {
        result,
        left: names(dir.path()),
        output: std::fs::read(&output).ok(),
    }
}

pub fn cancelled_at(
    bytes: &[u8],
    extension_in: &str,
    to: OutputFormat,
    cancel_at: usize,
) -> (Result<ConvertReport, IqlebError>, Vec<String>, usize) {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(format!("in.{extension_in}"));
    std::fs::write(&input, bytes).unwrap();
    let output = dir.path().join(format!("out.{}", extension(to)));
    let cancellation = ConversionCancellation::new();
    let calls = Cell::new(0);
    let result = convert_with_cancellation(&input, &output, &options(to), &cancellation, |_| {
        calls.set(calls.get() + 1);
        if calls.get() == cancel_at {
            cancellation.cancel();
        }
    });
    (result, names(dir.path()), calls.get())
}

pub const CLEAN_REFUSALS: [&str; 3] = ["read-failed", "audio-refused", "empty-input"];

pub fn is_clean(error: &IqlebError) -> bool {
    let kind = error.kind();
    CLEAN_REFUSALS.contains(&kind) || kind.starts_with("audio-")
}

pub fn assert_refused(outcome: &Outcome, input_extension: &str) {
    let error = outcome.result.as_ref().expect_err("the file converted");
    assert!(is_clean(error), "{} / {error}", error.kind());
    assert_eq!(outcome.left, [format!("in.{input_extension}")]);
}

pub fn assert_converted_or_refused(outcome: &Outcome, input_extension: &str, to: OutputFormat) {
    match &outcome.result {
        Ok(_) => {
            let output = format!("out.{}", extension(to));
            assert_eq!(outcome.left, [format!("in.{input_extension}"), output]);
        }
        Err(_) => assert_refused(outcome, input_extension),
    }
}

pub fn wav_file(channels: u16, frames: usize) -> Vec<u8> {
    wav(
        44_100,
        channels,
        Depth::S16,
        &signal(Depth::S16, usize::from(channels), frames),
    )
}

pub fn aiff_file(channels: u16, frames: usize) -> Vec<u8> {
    let data = swapped(&signal(Depth::S16, usize::from(channels), frames), 2);
    aiff_with(RATE_44100, channels, frames as u32, 16, None, &[], &data)
}

pub fn flac_file(channels: u16, frames: usize) -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    flac_from_wav(dir.path(), &wav_file(channels, frames), 5)
}

pub fn flac_from_wav(dir: &Path, wav_bytes: &[u8], level: u8) -> Vec<u8> {
    let input = dir.join("src.wav");
    let output = dir.join("src.flac");
    std::fs::write(&input, wav_bytes).unwrap();
    run_with(&input, &output, &flac_options(level)).unwrap();
    std::fs::read(output).unwrap()
}

pub fn targets(input_extension: &str) -> Vec<OutputFormat> {
    [OutputFormat::Wav, OutputFormat::Aiff, OutputFormat::Flac]
        .into_iter()
        .filter(|format| extension(*format) != input_extension)
        .collect()
}

pub fn assert_refused_everywhere(bytes: &[u8], input_extension: &str) {
    for to in targets(input_extension) {
        assert_refused(&convert_bytes(bytes, input_extension, to), input_extension);
    }
}

pub fn assert_every_route_clean(bytes: &[u8], input_extension: &str) {
    for to in targets(input_extension) {
        assert_converted_or_refused(
            &convert_bytes(bytes, input_extension, to),
            input_extension,
            to,
        );
    }
}

pub const WAV_DATA_SIZE_AT: usize = 40;
pub const FLAC_PACKED_AT: usize = 18;

pub fn with_wav_data_size(mut file: Vec<u8>, size: u32) -> Vec<u8> {
    file[WAV_DATA_SIZE_AT..WAV_DATA_SIZE_AT + 4].copy_from_slice(&size.to_le_bytes());
    file
}

pub fn with_flac_streaminfo(mut file: Vec<u8>, edit: impl FnOnce(u64) -> u64) -> Vec<u8> {
    let at = FLAC_PACKED_AT;
    let packed = u64::from_be_bytes(file[at..at + 8].try_into().unwrap());
    file[at..at + 8].copy_from_slice(&edit(packed).to_be_bytes());
    file
}

pub const FLAC_TOTAL_MASK: u64 = (1 << 36) - 1;

pub fn flac_block(kind: u8, last: bool, body: &[u8]) -> Vec<u8> {
    assert!(body.len() <= 0xFF_FFFF);
    let mut out = vec![kind | if last { 0x80 } else { 0 }];
    out.extend(&(body.len() as u32).to_be_bytes()[1..]);
    out.extend(body);
    out
}

pub fn flac_with_blocks(original: &[u8], blocks: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let streaminfo = flac_blocks(original).remove(0).1;
    let mut out = b"fLaC".to_vec();
    out.extend(flac_block(0, false, &streaminfo));
    for (index, (kind, body)) in blocks.iter().enumerate() {
        out.extend(flac_block(*kind, index + 1 == blocks.len(), body));
    }
    out.extend(&original[flac_audio_start(original)..]);
    out
}

pub fn vorbis_block(entries: &[String]) -> Vec<u8> {
    let mut body = 0_u32.to_le_bytes().to_vec();
    body.extend((entries.len() as u32).to_le_bytes());
    for entry in entries {
        body.extend((entry.len() as u32).to_le_bytes());
        body.extend(entry.as_bytes());
    }
    body
}

pub fn picture_block(kind: u32, data: &[u8]) -> Vec<u8> {
    let mut body = kind.to_be_bytes().to_vec();
    body.extend(9_u32.to_be_bytes());
    body.extend(b"image/png");
    body.extend(0_u32.to_be_bytes());
    body.extend([0; 16]);
    body.extend((data.len() as u32).to_be_bytes());
    body.extend(data);
    body
}

pub fn refusal(error: &IqlebError) -> &'static str {
    match error {
        IqlebError::AudioRefused { refusal, .. } => refusal,
        other => other.kind(),
    }
}
