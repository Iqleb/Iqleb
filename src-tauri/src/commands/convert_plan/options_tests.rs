use std::path::Path;

use iqleb_core::CsvOptions;

use super::*;

fn dialect(json: &str) -> DialectArgs {
    serde_json::from_str(json).expect("dialect args")
}

fn options(json: &str) -> ConvertOptions {
    batch_options(
        OutputFormat::Json,
        "snappy",
        122_880,
        dialect(json),
        ImageArgs::default(),
        None,
        None,
    )
    .expect("batch options")
}

fn delimited_options(json: &str) -> Result<ConvertOptions, AppError> {
    batch_options(
        OutputFormat::DelimitedText,
        "snappy",
        122_880,
        dialect("{}"),
        ImageArgs::default(),
        Some(serde_json::from_str(json).expect("delimited args")),
        None,
    )
}

fn convert_to_json(input: &Path, output: &Path, options: &ConvertOptions) -> String {
    iqleb_core::convert(input, output, options, |_| {}).expect("convert");
    std::fs::read_to_string(output).expect("read output")
}

#[test]
fn the_selected_dialect_reaches_every_file_of_the_plan() {
    let opts = options(r#"{"delimiter":";","noHeader":false,"allStrings":true}"#);
    assert_eq!(
        opts.csv,
        CsvOptions {
            encoding: None,
            delimiter: Some(b';'),
            quote: None,
            escape: None,
            comment: None,
            has_header: true,
            all_strings: true,
            detect_delimiter: true,
            detect_encoding: true,
            ..Default::default()
        }
    );
    assert!(opts.sheet.is_none());
}

#[test]
fn a_plan_without_a_chosen_dialect_detects_the_delimiter_and_the_encoding() {
    assert_eq!(
        options("{}").csv,
        CsvOptions {
            detect_delimiter: true,
            detect_encoding: true,
            ..CsvOptions::default()
        }
    );
}

#[test]
fn semicolon_headers_and_leading_zero_identifiers_survive_the_plan_dialect() {
    let dir = tempfile::tempdir().expect("temp dir");
    let chosen = options(r#"{"delimiter":";","allStrings":true}"#);

    for (name, id) in [("first", "007"), ("second", "0042")] {
        let input = dir.path().join(format!("{name}.csv"));
        std::fs::write(&input, format!("id;name\n{id};Ada\n")).expect("write input");

        let json = convert_to_json(&input, &dir.path().join(format!("{name}.json")), &chosen);
        assert!(json.contains(&format!(r#""id":"{id}""#)), "{json}");
        assert!(json.contains(r#""name":"Ada""#), "{json}");
    }

    let input = dir.path().join("first.csv");
    let defaulted = convert_to_json(&input, &dir.path().join("defaulted.json"), &options("{}"));
    assert!(defaulted.contains(r#""id":"007""#), "{defaulted}");
    assert!(defaulted.contains(r#""name":"Ada""#), "{defaulted}");

    let comma = options(r#"{"delimiter":","}"#);
    let restored = convert_to_json(&input, &dir.path().join("restored.json"), &comma);
    assert!(restored.contains(r#""id;name""#), "{restored}");
}

#[test]
fn custom_delimited_output_reaches_every_file_of_the_plan() {
    let dir = tempfile::tempdir().expect("temp dir");
    let chosen = delimited_options(r#"{"delimiter":";","header":false,"lineEnding":"crlf"}"#)
        .expect("delimited options");

    for name in ["first", "second"] {
        let input = dir.path().join(format!("{name}.csv"));
        std::fs::write(&input, "id,name\n1,Ada\n").expect("write input");
        let output = dir.path().join(format!("{name}.txt"));
        iqleb_core::convert(&input, &output, &chosen, |_| {}).expect("convert");
        assert_eq!(std::fs::read_to_string(&output).expect("read"), "1;Ada\r\n");
    }
}

#[test]
fn a_plan_without_delimited_args_keeps_the_default_output() {
    let defaulted = batch_options(
        OutputFormat::DelimitedText,
        "snappy",
        122_880,
        dialect("{}"),
        ImageArgs::default(),
        None,
        None,
    )
    .expect("batch options");
    assert_eq!(
        defaulted.delimited,
        iqleb_core::DelimitedOutputOptions::default()
    );
}

#[test]
fn an_invalid_delimiter_is_rejected_before_the_plan_starts() {
    let rejected = delimited_options(r#"{"delimiter":"ab"}"#).expect_err("invalid delimiter");
    let value = serde_json::to_value(&rejected).expect("serialize error");
    assert!(value["kind"].is_string(), "{value}");
}
