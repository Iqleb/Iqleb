use crate::common;

use common::write_file;
use iqleb_core::{
    convert, convert_to_writer, verify_output, ConvertOptions, CsvOptions, DelimitedOutputOptions,
    LineEnding, OutputFormat,
};

fn verified_output(csv: &str, delimiter: u8, header: bool, line_ending: LineEnding) -> String {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", csv);
    let output = dir.path().join("data.txt");
    let options = ConvertOptions {
        to: OutputFormat::DelimitedText,
        delimited: DelimitedOutputOptions {
            delimiter: Some(delimiter),
            header,
            line_ending,
        },
        ..Default::default()
    };
    let report = convert(&input, &output, &options, |_| {}).expect("convert succeeds");
    assert_eq!(report.rows, 2);
    verify_output(
        &input,
        &output,
        OutputFormat::DelimitedText,
        report.rows,
        None,
        &CsvOptions::default(),
        &options.delimited,
    )
    .expect("verify reads back every row");
    std::fs::read_to_string(&output).unwrap()
}

#[test]
fn custom_delimiter_and_header_options_round_trip() {
    let written = verified_output(
        "name,city,note\nAlice,Paris,hello\nBob,Tokyo,world\n",
        b';',
        true,
        LineEnding::Lf,
    );
    assert_eq!(
        written,
        "name;city;note\nAlice;Paris;hello\nBob;Tokyo;world\n"
    );
}

#[test]
fn headerless_delimited_output_does_not_lose_first_row() {
    let written = verified_output(
        "name,count\napple,10\nbanana,20\n",
        b'\t',
        false,
        LineEnding::Lf,
    );
    assert_eq!(written, "apple\t10\nbanana\t20\n");
}

#[test]
fn crlf_line_ending_is_respected() {
    let written = verified_output("col1,col2\n1,2\n3,4\n", b'|', true, LineEnding::Crlf);
    assert_eq!(written, "col1|col2\r\n1|2\r\n3|4\r\n");
}

#[test]
fn complex_data_with_quotes_unicode_and_newlines() {
    let written = verified_output("greeting,description\n\"Hello, \"\"World\"\"!\",\"multiline\ntext\"\n\"مرحبا\",\"Emoji 🚀 and ; separator\"\n", b';', true, LineEnding::Lf);
    assert!(written.contains("\"Hello, \"\"World\"\"!\""));
    assert!(written.contains("مرحبا"));
    assert!(written.contains("\"Emoji 🚀 and ; separator\""));
}

#[test]
fn custom_delimiter_rejected_on_fixed_targets() {
    let dir = tempfile::tempdir().unwrap();
    let csv_input = write_file(dir.path(), "data.csv", "a,b\n1,2\n");
    let tsv_input = write_file(dir.path(), "data.tsv", "a\tb\n1\t2\n");

    let cases = [
        (&csv_input, OutputFormat::Tsv),
        (&csv_input, OutputFormat::Psv),
        (&csv_input, OutputFormat::Parquet),
        (&tsv_input, OutputFormat::Csv),
    ];

    for (input, target) in cases {
        let output = dir.path().join(format!("out.{}", target.extension()));
        let options = ConvertOptions {
            to: target,
            delimited: DelimitedOutputOptions {
                delimiter: Some(b';'),
                ..Default::default()
            },
            ..Default::default()
        };
        let err = convert(input, &output, &options, |_| {})
            .expect_err("custom delimiter must be rejected on fixed targets");
        assert_eq!(err.kind(), "unsupported-output-delimiter");
    }
}

#[test]
fn invalid_delimiters_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", "a,b\n1,2\n");
    let output = dir.path().join("data.txt");

    for bad_delim in [b'"', b'\r', b'\n', 0, 0x01, 0x1F, 0x7F] {
        let options = ConvertOptions {
            to: OutputFormat::DelimitedText,
            delimited: DelimitedOutputOptions {
                delimiter: Some(bad_delim),
                ..Default::default()
            },
            ..Default::default()
        };
        let err = convert(&input, &output, &options, |_| {})
            .expect_err("invalid delimiter must be rejected");
        assert_eq!(err.kind(), "invalid-output-delimiter");
    }
}

#[test]
fn delimited_text_defaults_to_comma_when_delimiter_none() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", "x,y\n10,20\n");
    let output = dir.path().join("data.txt");
    let options = ConvertOptions {
        to: OutputFormat::DelimitedText,
        delimited: DelimitedOutputOptions {
            delimiter: None,
            header: true,
            line_ending: LineEnding::Lf,
        },
        ..Default::default()
    };
    let report = convert(&input, &output, &options, |_| {}).expect("convert succeeds");
    assert_eq!(report.rows, 1);
    let written = std::fs::read_to_string(&output).unwrap();
    assert_eq!(written, "x,y\n10,20\n");
}

#[test]
fn convert_to_writer_supports_delimited_text() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", "h1,h2\nv1,v2\n");
    let mut out = Vec::new();
    let options = ConvertOptions {
        to: OutputFormat::DelimitedText,
        delimited: DelimitedOutputOptions {
            delimiter: Some(b'\t'),
            header: true,
            line_ending: LineEnding::Lf,
        },
        ..Default::default()
    };
    let report = convert_to_writer(&input, &options, &mut out, |_| {}).expect("writer succeeds");
    assert_eq!(report.rows, 1);
    assert_eq!(String::from_utf8(out).unwrap(), "h1\th2\nv1\tv2\n");
}
