use crate::common;
use common::{convert_to, write_file};
use iqleb_core::{convert, ConvertOptions, OutputFormat};

fn looks_like_jsonl_message(name: &str, content: &str) -> String {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = write_file(dir.path(), name, content);
    let from_inspect = inspect_error(&input);
    let output = dir.path().join("output.parquet");
    let from_convert = convert(&input, &output, &ConvertOptions::default(), |_| {})
        .expect_err("convert must refuse")
        .to_string();
    assert_eq!(from_inspect, from_convert);
    from_convert
}

fn inspect_error(path: &std::path::Path) -> String {
    iqleb_core::inspect(path, None)
        .expect_err("inspect must refuse")
        .to_string()
}

#[test]
fn jsonl_in_json_file_gets_hint_for_lf_and_crlf() {
    for ending in ["\n", "\r\n"] {
        let content = format!("{{\"a\":1}}{ending}{{\"a\":2}}{ending}");
        let message = looks_like_jsonl_message("events.json", &content);
        assert!(message.contains("at line 2, col 1"), "{message}");
        assert!(message.contains("looks like JSON Lines"), "{message}");
        assert!(message.contains(".jsonl or .ndjson"), "{message}");
    }
}

#[test]
fn jsonl_in_json_file_blank_line_gets_hint() {
    let message = looks_like_jsonl_message(
        "events.json",
        "{\"a\":1}

{\"a\":2}
",
    );
    assert!(message.contains("at line 3, col 1"), "{message}");
    assert!(message.contains("looks like JSON Lines"), "{message}");
}

#[test]
fn same_line_and_array_root_trailing_content_is_refused_as_damaged() {
    for content in [
        r#"{"a":1} {"b":2}"#,
        r#"[{"a":1}] {"extra":2}"#,
        "[{\"a\":1}]
{\"extra\":2}",
        r#"[{"a":1}] x"#,
    ] {
        let message = looks_like_jsonl_message("records.json", content);
        assert!(
            message.contains("the JSON is damaged or not valid at line"),
            "{content}: {message}"
        );
        assert!(!message.contains("JSON Lines"), "{content}: {message}");
    }
}

fn compress(wrapper: &str, content: &str) -> Vec<u8> {
    use std::io::Write;
    match wrapper {
        "gz" => {
            let mut encoder =
                flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(content.as_bytes()).expect("gzip write");
            encoder.finish().expect("gzip finish")
        }
        _ => zstd::encode_all(content.as_bytes(), 0).expect("zstd encode"),
    }
}

#[test]
fn jsonl_in_compressed_json_file_names_the_wrapped_jsonl_name() {
    let dir = tempfile::tempdir().expect("tempdir");
    let content = "{\"a\":1}\n{\"a\":2}\n";
    for wrapper in ["gz", "zst"] {
        let input = write_file(
            dir.path(),
            &format!("events.json.{wrapper}"),
            compress(wrapper, content),
        );
        let message = inspect_error(&input);
        assert!(
            message.contains(&format!(
                "name it .jsonl.{wrapper} or .ndjson.{wrapper} to read it"
            )),
            "{message}"
        );
        let renamed = write_file(
            dir.path(),
            &format!("events.jsonl.{wrapper}"),
            compress(wrapper, content),
        );
        let converted = convert_to(&renamed, OutputFormat::Csv);
        assert_eq!(std::fs::read_to_string(converted).unwrap(), "a\n1\n2\n");
    }
}

#[test]
fn jsonl_in_upper_case_json_file_keeps_the_plain_hint() {
    let message = looks_like_jsonl_message("EVENTS.JSON", "{\"a\":1}\n{\"a\":2}\n");
    assert!(
        message.contains("name it .jsonl or .ndjson to read it"),
        "{message}"
    );
}
