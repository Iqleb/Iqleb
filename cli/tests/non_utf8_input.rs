use crate::common::{run_on, run_on_two, stderr_of, utf16le, write_file};

fn utf32le(text: &str) -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xFE, 0x00, 0x00];
    bytes.extend(text.chars().flat_map(|c| (c as u32).to_le_bytes()));
    bytes
}

fn convert_json(input: &std::path::Path) -> (std::process::Output, serde_json::Value) {
    let result = run_on_two(
        &["convert", "--json", "--to", "jsonl", "-o"],
        input.with_extension("out.jsonl"),
        input,
    );
    let summary = serde_json::from_slice(&result.stdout).unwrap();
    (result, summary)
}

#[test]
fn a_utf32_text_file_is_refused_as_not_utf8_without_a_tabular_warning() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "unicode_text.txt",
        utf32le("name\tcity\nZoë\tMünchen\n"),
    );

    let (result, summary) = convert_json(&input);

    assert!(!result.status.success());
    assert_eq!(summary["results"][0]["errorKind"], "invalid-data");
    assert_eq!(
        summary["results"][0]["errorFields"]["detailTag"],
        "not-utf8"
    );
    assert_eq!(summary["results"][0]["errorFields"]["encoding"], "utf-32le");
    let message = summary["results"][0]["error"].as_str().unwrap();
    assert!(message.contains("UTF-32LE"), "{message}");
    assert!(message.contains("re-save the file as UTF-8"), "{message}");
    assert!(!stderr_of(&result).contains("doesn't look like tabular data"));
}

#[test]
fn an_undetected_windows_1252_csv_names_its_line_and_byte() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "cp1252.csv", b"name,price\nZoe,\xA35\n");

    let (result, summary) = convert_json(&input);

    assert!(!result.status.success());
    assert_eq!(summary["results"][0]["errorKind"], "invalid-data");
    assert_eq!(
        summary["results"][0]["errorFields"]["detailTag"],
        "not-utf8-delimited"
    );
    assert_eq!(summary["results"][0]["errorFields"]["line"], "2");
    assert_eq!(summary["results"][0]["errorFields"]["byte"], "0xA3");
}

#[test]
fn a_utf16_json_file_is_not_reported_as_a_structural_json_error() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "u16.json", utf16le("[{\"id\":1}]"));

    let (result, summary) = convert_json(&input);

    assert!(!result.status.success());
    assert_eq!(summary["results"][0]["errorKind"], "invalid-data");
    assert_eq!(
        summary["results"][0]["errorFields"]["detailTag"],
        "not-utf8"
    );
}

#[test]
fn an_undetected_windows_1252_csv_refusal_names_the_input_encoding_option() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "legacy.csv",
        b"name,price\nJose,\xA312\nAnna,\xA37\n",
    );

    let (result, summary) = convert_json(&input);

    assert!(!result.status.success());
    assert_eq!(
        summary["results"][0]["errorFields"]["detailTag"],
        "not-utf8-delimited"
    );
    let message = summary["results"][0]["error"].as_str().unwrap();
    assert!(
        message.contains("set the input encoding to windows-1252")
            && message.contains("--input-encoding on the command line"),
        "{message}"
    );
    assert!(message.contains("re-save the file as UTF-8"), "{message}");
}

#[test]
fn a_json_top_level_key_with_a_bad_byte_gets_the_utf8_refusal_in_every_mode() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "key-top.json",
        b"{\"no\xe9te\":1,\"data\":[{\"a\":1}]}",
    );

    let (result, summary) = convert_json(&input);
    assert!(!result.status.success());
    let fields = &summary["results"][0]["errorFields"];
    assert_eq!(summary["results"][0]["errorKind"], "invalid-data");
    assert_eq!(fields["detailTag"], "not-utf8");
    assert_eq!(fields["line"], "1");
    assert_eq!(fields["byte"], "0xE9");
    assert!(!input.with_extension("out.jsonl").exists());

    let verified = run_on_two(
        &["convert", "--verify", "--json", "--to", "csv", "-o"],
        input.with_extension("v.csv"),
        &input,
    );
    assert!(!verified.status.success());
    let verified: serde_json::Value = serde_json::from_slice(&verified.stdout).unwrap();
    assert_eq!(
        verified["results"][0]["errorFields"]["detailTag"],
        "not-utf8"
    );

    let inspected = run_on(&["inspect", "--json"], &input);
    assert!(!inspected.status.success());
    let text = String::from_utf8_lossy(&inspected.stdout).into_owned()
        + &String::from_utf8_lossy(&inspected.stderr);
    assert!(text.contains("expected UTF-8 text"), "{text}");
    assert!(text.contains("0xE9"), "{text}");
    assert!(text.contains("re-save the file as UTF-8"), "{text}");
}
