use std::path::Path;

use iqleb_core::{
    convert, convert_with, inspect, Codec, ConversionCancellation, ConvertOptions, ConvertReport,
    DelimitedOutputOptions, InputFormat, IqlebError, LineEnding, OnExisting, OutputFormat,
    ResourceArbiter, DEFAULT_ZSTD_LEVEL,
};

use super::support::{options as to, write_input, zip_of};

fn run(input: &Path, output: &Path, options: &ConvertOptions) -> ConvertReport {
    let report = convert(input, output, options, |_| {}).unwrap();
    assert_eq!(report.input_bytes, std::fs::metadata(input).unwrap().len());
    assert_eq!(
        report.output_bytes,
        std::fs::metadata(output).unwrap().len()
    );
    report
}

fn wav_tone() -> Vec<u8> {
    let data: Vec<u8> = (0..800i16)
        .flat_map(|n| ((n % 64 - 32) * 256).to_le_bytes())
        .collect();
    let mut wav = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&8000u32.to_le_bytes());
    wav.extend_from_slice(&16000u32.to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(data.len() as u32).to_le_bytes());
    wav.extend_from_slice(&data);
    wav
}

#[test]
fn default_options_convert_a_csv_table_to_parquet() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_input(dir.path(), "people.csv", b"id,name\n1,ada\n2,grace\n");
    let output = dir.path().join("people.parquet");

    let report = run(&input, &output, &ConvertOptions::default());

    assert_eq!(report.rows, 2);
    let written = inspect(&output, None).unwrap();
    assert_eq!(written.format, InputFormat::Parquet);
    assert_eq!(written.row_count, Some(2));
}

#[test]
fn tabular_values_survive_a_parquet_round_trip_with_custom_codec_and_line_ending() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_input(dir.path(), "people.csv", b"id,name\n1,ada\n2,grace\n");
    let parquet = dir.path().join("people.parquet");
    let csv = dir.path().join("back.csv");

    run(
        &input,
        &parquet,
        &ConvertOptions {
            codec: Codec::Zstd {
                level: DEFAULT_ZSTD_LEVEL,
            },
            verify_values: true,
            ..Default::default()
        },
    );
    run(
        &parquet,
        &csv,
        &ConvertOptions {
            to: OutputFormat::Csv,
            delimited: DelimitedOutputOptions {
                line_ending: LineEnding::Crlf,
                ..Default::default()
            },
            ..Default::default()
        },
    );

    assert_eq!(
        std::fs::read_to_string(&csv).unwrap(),
        "id,name\r\n1,ada\r\n2,grace\r\n"
    );
}

#[test]
fn an_image_converts_to_png_and_keeps_its_dimensions() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_input(dir.path(), "dots.ppm", b"P3\n2 1\n255\n255 0 0 0 0 255\n");
    let output = dir.path().join("dots.png");

    run(&input, &output, &to(OutputFormat::Png));

    let image = inspect(&output, None).unwrap().image.unwrap();
    assert_eq!((image.width, image.height), (2, 1));
}

#[test]
fn wav_audio_converts_to_flac_without_changing_its_shape() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_input(dir.path(), "tone.wav", &wav_tone());
    let output = dir.path().join("tone.flac");

    run(&input, &output, &to(OutputFormat::Flac));

    let audio = inspect(&output, None).unwrap().audio.unwrap();
    assert_eq!(audio.sample_rate, 8000);
    assert_eq!(audio.channels, 1);
    assert!(!audio.lossy);
}

#[test]
fn srt_captions_convert_to_webvtt() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_input(
        dir.path(),
        "talk.srt",
        b"1\n00:00:01,000 --> 00:00:02,500\nHello there\n\n",
    );
    let output = dir.path().join("talk.vtt");

    run(&input, &output, &to(OutputFormat::Vtt));

    let vtt = std::fs::read_to_string(&output).unwrap();
    assert!(vtt.starts_with("WEBVTT"), "{vtt}");
    assert!(vtt.contains("00:00:01.000 --> 00:00:02.500"), "{vtt}");
    assert!(vtt.contains("Hello there"), "{vtt}");
}

#[test]
fn a_zip_archive_converts_to_a_tar_archive_with_the_same_files() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_input(
        dir.path(),
        "bundle.zip",
        &zip_of(&[("a.txt", "one"), ("b.txt", "two")]),
    );
    let output = dir.path().join("bundle.tar");

    run(&input, &output, &to(OutputFormat::Tar));

    let archive = inspect(&output, None).unwrap().archive.unwrap();
    assert_eq!(archive.files, 2);
}

#[test]
fn a_markdown_document_converts_to_docx_and_reports_document_details() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_input(dir.path(), "note.md", b"# Title\n\nBody text.\n");
    let output = dir.path().join("note.docx");

    let report = run(&input, &output, &to(OutputFormat::Docx));

    assert!(report.document.is_some());
    let document = inspect(&output, None).unwrap().document.unwrap();
    assert_eq!(document.headings, 1);
}

#[test]
fn convert_with_accepts_a_caller_resource_policy_and_keeps_an_existing_file() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_input(dir.path(), "rows.csv", b"n\n1\n");
    let output = dir.path().join("rows.jsonl");
    std::fs::write(&output, "keep me").unwrap();

    let refused = convert_with(
        &input,
        &output,
        &to(OutputFormat::Jsonl),
        OnExisting::Preserve,
        &ResourceArbiter::new(2, 512 * 1024 * 1024),
        &ConversionCancellation::new(),
        |_| {},
    );

    assert!(matches!(refused, Err(IqlebError::WriteFailed { .. })));
    assert_eq!(std::fs::read_to_string(&output).unwrap(), "keep me");

    convert_with(
        &input,
        &output,
        &to(OutputFormat::Jsonl),
        OnExisting::Replace,
        &ResourceArbiter::new(2, 512 * 1024 * 1024),
        &ConversionCancellation::new(),
        |_| {},
    )
    .unwrap();

    assert_eq!(std::fs::read_to_string(&output).unwrap(), "{\"n\":1}\n");
}
