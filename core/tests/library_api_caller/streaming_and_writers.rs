use std::io::{Error, ErrorKind, Write};
use std::path::Path;

use iqleb_core::{
    allowed_outputs, convert, convert_to_writer, convert_to_writer_with_cancellation,
    ConversionCancellation, ConvertOptions, DelimitedOutputOptions, InputFormat, IqlebError,
    LineEnding, OutputFormat,
};

use super::support::write_input;

const TABLE: &[u8] = b"id,name,note\n1,ada,\"a,b;c\"\n2,grace,\n";

const TEXT_OUTPUTS: [OutputFormat; 6] = [
    OutputFormat::Tsv,
    OutputFormat::Psv,
    OutputFormat::DelimitedText,
    OutputFormat::Json,
    OutputFormat::Jsonl,
    OutputFormat::Markdown,
];

struct BrokenPipe;

impl Write for BrokenPipe {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(Error::from(ErrorKind::BrokenPipe))
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Err(Error::from(ErrorKind::BrokenPipe))
    }
}

fn options(format: OutputFormat) -> ConvertOptions {
    ConvertOptions {
        to: format,
        delimited: DelimitedOutputOptions {
            delimiter: (format == OutputFormat::DelimitedText).then_some(b';'),
            ..Default::default()
        },
        ..Default::default()
    }
}

fn assert_parity(input: &Path, options: &ConvertOptions) -> Vec<u8> {
    let output = input.with_file_name(format!("file-output.{}", options.to.extension()));
    let from_file = convert(input, &output, options, |_| {}).unwrap();
    let mut memory = Vec::new();
    let from_writer = convert_to_writer(input, options, &mut memory, |_| {}).unwrap();

    assert!(!memory.is_empty(), "{:?}", options.to);
    assert_eq!(memory, std::fs::read(&output).unwrap(), "{:?}", options.to);
    assert_eq!(from_writer.rows, from_file.rows, "{:?}", options.to);
    assert_eq!(from_writer.input_bytes, from_file.input_bytes);
    assert_eq!(from_writer.notes, from_file.notes, "{:?}", options.to);
    memory
}

#[test]
fn every_text_output_streams_the_same_bytes_as_the_file_conversion() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_input(dir.path(), "table.csv", TABLE);

    for format in TEXT_OUTPUTS {
        assert!(allowed_outputs(InputFormat::Csv).contains(&format));
        assert_parity(&input, &options(format));
    }

    let lines = write_input(
        dir.path(),
        "rows.jsonl",
        b"{\"id\":1,\"name\":\"ada\"}\n{\"id\":2,\"name\":null}\n",
    );
    assert_parity(&lines, &options(OutputFormat::Csv));
}

#[test]
fn custom_delimited_settings_apply_to_the_writer_as_they_do_to_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_input(dir.path(), "table.csv", TABLE);
    let custom = ConvertOptions {
        to: OutputFormat::DelimitedText,
        delimited: DelimitedOutputOptions {
            delimiter: Some(b';'),
            header: false,
            line_ending: LineEnding::Crlf,
        },
        ..Default::default()
    };

    let written = assert_parity(&input, &custom);

    assert_eq!(written, b"1;ada;\"a,b;c\"\r\n2;grace;\r\n");
}

#[test]
fn document_inputs_stream_the_same_markdown_html_and_plain_text_as_files() {
    let dir = tempfile::tempdir().unwrap();
    let markdown = write_input(dir.path(), "note.md", b"# Title\n\nBody *text*.\n");
    let docx = dir.path().join("note.docx");
    convert(&markdown, &docx, &options(OutputFormat::Docx), |_| {}).unwrap();

    for (input, format) in [
        (&markdown, OutputFormat::Html),
        (&markdown, OutputFormat::PlainText),
        (&docx, OutputFormat::Markdown),
        (&docx, OutputFormat::Html),
        (&docx, OutputFormat::PlainText),
    ] {
        let written = assert_parity(input, &options(format));
        assert!(String::from_utf8(written).unwrap().contains("Title"));
    }
}

#[test]
fn outputs_that_cannot_stream_are_refused_before_anything_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_input(dir.path(), "table.csv", TABLE);
    let refused = allowed_outputs(InputFormat::Csv)
        .iter()
        .filter(|format| !TEXT_OUTPUTS.contains(format));
    let mut checked = 0;

    for &format in refused {
        let mut memory = Vec::new();
        let error = convert_to_writer(&input, &options(format), &mut memory, |_| {}).unwrap_err();

        assert!(
            matches!(error, IqlebError::UnsupportedStreamingOutput { to } if to == format),
            "{format:?}: {error:?}"
        );
        assert!(memory.is_empty(), "{format:?}");
        checked += 1;
    }

    assert!(checked > 0);
}

#[test]
fn a_cancelled_streaming_conversion_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_input(dir.path(), "table.csv", TABLE);
    let cancellation = ConversionCancellation::new();
    cancellation.cancel();
    let mut memory = Vec::new();

    let error = convert_to_writer_with_cancellation(
        &input,
        &options(OutputFormat::Jsonl),
        &mut memory,
        &cancellation,
        |_| {},
    )
    .unwrap_err();

    assert!(matches!(error, IqlebError::Cancelled { .. }), "{error:?}");
    assert!(memory.is_empty());
}

#[test]
fn a_failing_writer_is_reported_as_a_write_failure() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_input(dir.path(), "table.csv", TABLE);

    let error =
        convert_to_writer(&input, &options(OutputFormat::Jsonl), BrokenPipe, |_| {}).unwrap_err();

    assert!(matches!(error, IqlebError::WriteFailed { .. }), "{error:?}");
}
