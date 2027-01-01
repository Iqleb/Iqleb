use crate::common;
use crate::common::options::options_for;

use common::{convert_to, inspect, schema_of, write_file};
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression as GzLevel;
use iqleb_core::{convert, inspect_with, CsvOptions, OutputFormat};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

fn gzip(dir: &Path, name: &str, content: &[u8]) -> PathBuf {
    let path = dir.join(name);
    let mut enc = GzEncoder::new(Vec::new(), GzLevel::default());
    enc.write_all(content).unwrap();
    std::fs::write(&path, enc.finish().unwrap()).unwrap();
    path
}

fn gunzip(path: &Path) -> Vec<u8> {
    let compressed = std::fs::read(path).unwrap();
    let mut decoder = GzDecoder::new(&compressed[..]);
    let mut decompressed = Vec::new();
    decoder.read_to_end(&mut decompressed).unwrap();
    decompressed
}

#[test]
fn psv_inspect_and_convert_uses_pipe_defaults_without_options() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "data.psv",
        "name|age|city\nAlice|30|Berlin\nBob|25|Cairo\n",
    );

    let info = inspect(&input);
    assert_eq!(info.format.to_string(), "PSV");
    assert_eq!(info.row_count, Some(2));
    assert_eq!(
        schema_of(&info),
        vec![
            ("name".to_string(), "string".to_string()),
            ("age".to_string(), "integer".to_string()),
            ("city".to_string(), "string".to_string()),
        ]
    );

    let jsonl = convert_to(&input, OutputFormat::Jsonl);
    assert_eq!(
        std::fs::read_to_string(jsonl).unwrap(),
        "{\"name\":\"Alice\",\"age\":30,\"city\":\"Berlin\"}\n\
         {\"name\":\"Bob\",\"age\":25,\"city\":\"Cairo\"}\n"
    );
}

#[test]
fn psv_output_produces_pipe_delimited_file() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "input.jsonl",
        "{\"id\":1,\"label\":\"item_a\",\"active\":true}\n\
         {\"id\":2,\"label\":\"item_b\",\"active\":false}\n",
    );

    let psv = convert_to(&input, OutputFormat::Psv);
    assert_eq!(psv.extension().and_then(|e| e.to_str()), Some("psv"));
    assert_eq!(
        std::fs::read_to_string(&psv).unwrap(),
        "id|label|active\n1|item_a|true\n2|item_b|false\n"
    );
}

#[test]
fn psv_gz_input_and_output() {
    let dir = tempfile::tempdir().unwrap();
    let raw = "id|value\n10|hello\n20|world\n";
    let input_gz = gzip(dir.path(), "data.psv.gz", raw.as_bytes());

    let info = inspect(&input_gz);
    assert_eq!(info.format.to_string(), "PSV");
    assert_eq!(info.row_count, Some(2));
    assert_eq!(info.columns.len(), 2);

    let jsonl = convert_to(&input_gz, OutputFormat::Jsonl);
    assert_eq!(
        std::fs::read_to_string(jsonl).unwrap(),
        "{\"id\":10,\"value\":\"hello\"}\n{\"id\":20,\"value\":\"world\"}\n"
    );

    let src = write_file(
        dir.path(),
        "source.jsonl",
        "{\"id\":10,\"value\":\"hello\"}\n{\"id\":20,\"value\":\"world\"}\n",
    );
    let out_gz = dir.path().join("out.psv.gz");
    let options = options_for(OutputFormat::Psv);
    convert(&src, &out_gz, &options, |_| {}).unwrap();

    let decompressed = gunzip(&out_gz);
    assert_eq!(String::from_utf8(decompressed).unwrap(), raw);
}

#[test]
fn same_format_psv_to_psv_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "records.psv", "a|b\n1|2\n");
    let output = dir.path().join("out.psv");
    let options = options_for(OutputFormat::Psv);
    let err = convert(&input, &output, &options, |_| {}).unwrap_err();
    assert!(matches!(
        err,
        iqleb_core::IqlebError::UnsupportedConversion {
            from: iqleb_core::InputFormat::Psv,
            to: iqleb_core::OutputFormat::Psv
        }
    ));
}

#[test]
fn single_column_psv_preserves_single_column_without_sniff_confusion() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "single.psv",
        "notes\nfirst note, with a comma\nsecond note\twith a tab\nthird note\n",
    );

    let info = inspect(&input);
    assert_eq!(info.format.to_string(), "PSV");
    assert_eq!(info.columns.len(), 1);
    assert_eq!(info.columns[0].name, "notes");
    assert_eq!(info.row_count, Some(3));

    let jsonl = convert_to(&input, OutputFormat::Jsonl);
    assert_eq!(
        std::fs::read_to_string(jsonl).unwrap(),
        "{\"notes\":\"first note, with a comma\"}\n\
         {\"notes\":\"second note\\twith a tab\"}\n\
         {\"notes\":\"third note\"}\n"
    );
}

#[test]
fn psv_handles_quoted_pipes_newlines_and_quotes() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "complex.psv",
        "id|text|extra\n1|\"pipe | inside\"|ok\n2|\"multi\nline\ntext\"|fine\n3|\"embedded \"\"quotes\"\"\"|end\n",
    );

    let info = inspect(&input);
    assert_eq!(info.columns.len(), 3);
    assert_eq!(info.row_count, Some(3));

    let jsonl = convert_to(&input, OutputFormat::Jsonl);
    assert_eq!(
        std::fs::read_to_string(jsonl).unwrap(),
        "{\"id\":1,\"text\":\"pipe | inside\",\"extra\":\"ok\"}\n\
         {\"id\":2,\"text\":\"multi\\nline\\ntext\",\"extra\":\"fine\"}\n\
         {\"id\":3,\"text\":\"embedded \\\"quotes\\\"\",\"extra\":\"end\"}\n"
    );
}

#[test]
fn explicit_delimiter_override_on_psv_file() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "overridden.psv", "col1;col2\nval1;val2\n");

    let default_info = inspect(&input);
    assert_eq!(default_info.columns.len(), 1);

    let opts = CsvOptions {
        delimiter: Some(b';'),
        ..Default::default()
    };
    let info = inspect_with(&input, None, &opts).unwrap();
    assert_eq!(info.columns.len(), 2);
    assert_eq!(info.columns[0].name, "col1");
    assert_eq!(info.columns[1].name, "col2");
}

#[test]
fn round_trip_values_through_psv_from_non_psv_tabular_source() {
    let dir = tempfile::tempdir().unwrap();
    let jsonl_src = write_file(
        dir.path(),
        "source.jsonl",
        "{\"name\":\"Widget\",\"qty\":42,\"price\":19.99,\"available\":true}\n\
         {\"name\":\"Gadget\",\"qty\":0,\"price\":0.5,\"available\":false}\n",
    );

    let psv = convert_to(&jsonl_src, OutputFormat::Psv);
    assert_eq!(
        std::fs::read_to_string(&psv).unwrap(),
        "name|qty|price|available\nWidget|42|19.99|true\nGadget|0|0.5|false\n"
    );

    let roundtrip_jsonl = convert_to(&psv, OutputFormat::Jsonl);
    assert_eq!(
        std::fs::read_to_string(roundtrip_jsonl).unwrap(),
        "{\"name\":\"Widget\",\"qty\":42,\"price\":19.99,\"available\":true}\n\
         {\"name\":\"Gadget\",\"qty\":0,\"price\":0.5,\"available\":false}\n"
    );
}
