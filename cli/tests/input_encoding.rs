use crate::common::{
    run_args, run_on, run_on_two, run_with_stdin, stderr_of, stdout_of, utf16le, write_file,
};

const TABLE: &str = "name;city\nZoë;München\nJosé;São Paulo\n";

fn windows_1252(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| match c {
            'ë' => 0xEB,
            'é' => 0xE9,
            'ü' => 0xFC,
            'ã' => 0xE3,
            other => other as u8,
        })
        .collect()
}

#[test]
fn a_windows_1252_file_converts_when_the_encoding_is_declared() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "legacy.csv", windows_1252(TABLE));
    let output = dir.path().join("legacy.jsonl");

    let result = run_on_two(
        &[
            "convert",
            "--input-encoding",
            "windows-1252",
            "--delimiter",
            ";",
            "-o",
        ],
        &output,
        &input,
    );

    assert!(result.status.success(), "{}", stderr_of(&result));
    let text = std::fs::read_to_string(output).unwrap();
    assert!(text.contains("\"name\":\"Zoë\""), "{text}");
    assert!(text.contains("\"city\":\"São Paulo\""), "{text}");
}

#[test]
fn a_utf16_unicode_text_file_converts_and_inspects_without_a_flag() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "unicode_text.txt",
        utf16le("name\tcity\nZoë\tMünchen\n"),
    );
    let output = dir.path().join("unicode_text.jsonl");

    let converted = run_on_two(&["convert", "-o"], &output, &input);
    assert!(converted.status.success(), "{}", stderr_of(&converted));
    assert!(std::fs::read_to_string(output)
        .unwrap()
        .contains("\"city\":\"München\""));

    let inspected = run_on(&["inspect", "--json"], &input);
    assert!(inspected.status.success(), "{}", stderr_of(&inspected));
    let summary: serde_json::Value = serde_json::from_slice(&inspected.stdout).unwrap();
    assert_eq!(summary["columns"][1]["name"], "city");
    assert!(stdout_of(&inspected).contains("München"));
}

#[test]
fn utf16le_declared_for_stdin_is_decoded() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("piped.jsonl");

    let result = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "csv",
            "--input-encoding",
            "utf-16le",
            "-o",
            output.to_str().unwrap(),
        ],
        &utf16le("name,city\nZoë,München\n")[2..],
    );

    assert!(result.status.success(), "{}", stderr_of(&result));
    assert!(std::fs::read_to_string(output)
        .unwrap()
        .contains("\"name\":\"Zoë\""));
}

#[test]
fn a_contradictory_byte_order_mark_is_refused_with_its_fields() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "marked.csv", utf16le("a,b\n1,2\n"));

    let result = run_on_two(
        &[
            "convert",
            "--json",
            "--input-encoding",
            "utf-8",
            "--to",
            "jsonl",
            "-o",
        ],
        dir.path().join("marked.jsonl"),
        &input,
    );

    assert!(!result.status.success());
    let summary: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(summary["results"][0]["errorKind"], "invalid-data");
    let fields = &summary["results"][0]["errorFields"];
    assert_eq!(fields["detailTag"], "encoding-conflict");
    assert_eq!(fields["declared"], "UTF-8");
    assert_eq!(fields["found"], "UTF-16LE");
}

#[test]
fn an_unsupported_encoding_name_is_rejected_by_the_parser() {
    let result = run_args(&["convert", "--input-encoding", "latin-1", "a.csv"]);

    assert!(!result.status.success());
    let message = stderr_of(&result);
    assert!(message.contains("windows-1252"), "{message}");
    assert!(message.contains("utf-16le"), "{message}");
}
