use crate::common::{convert_in as convert, stderr_of, write_file};
use serde_json::Value;
use std::path::Path;

const CSV: &str = "id,name\n1,Amina\n";
const JSONL: &[u8] = b"{\"id\":1,\"name\":\"Amina\"}\n";

fn assert_converts(dir: &Path, input: &str, expected: &str) {
    write_file(dir, input, CSV);
    let output = convert(dir, &[input, "--to", "jsonl", "--json"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{input}: {}",
        stderr_of(&output)
    );
    let summary: Value = serde_json::from_slice(&output.stdout).expect("json summary");
    assert_eq!(summary["results"][0]["input"], input);
    assert_eq!(summary["results"][0]["output"], expected);
    assert_eq!(std::fs::read(dir.join(expected)).unwrap(), JSONL, "{input}");
}

#[test]
fn unusual_but_portable_names_keep_their_stem_in_the_output_name() {
    let dir = tempfile::tempdir().unwrap();
    for (input, expected) in [
        ("with several  spaces.csv", "with several  spaces.jsonl"),
        ("it's data.csv", "it's data.jsonl"),
        ("$HOME & (1) [2] {3};#.csv", "$HOME & (1) [2] {3};#.jsonl"),
        ("بيانات العملاء.csv", "بيانات العملاء.jsonl"),
        ("שלום-mixed.csv", "שלום-mixed.jsonl"),
        ("café-日本語-🙂.csv", "café-日本語-🙂.jsonl"),
        ("a.b.c.csv", "a.b.c.jsonl"),
        ("archive.json.backup.csv", "archive.json.backup.jsonl"),
        (".hidden.csv", ".hidden.jsonl"),
    ] {
        assert_converts(dir.path(), input, expected);
    }
}

#[test]
fn input_extensions_are_read_in_any_letter_case() {
    let dir = tempfile::tempdir().unwrap();
    for (input, expected) in [("shout.CSV", "shout.jsonl"), ("mixed.CsV", "mixed.jsonl")] {
        assert_converts(dir.path(), input, expected);
    }
    write_file(dir.path(), "picture.PPM", b"P6\n1 1\n255\nabc");
    let written = convert(dir.path(), &["picture.PPM", "--to", "png"]);
    assert_eq!(written.status.code(), Some(0), "{}", stderr_of(&written));
    std::fs::rename(dir.path().join("picture.png"), dir.path().join("LOUD.PNG")).unwrap();
    let read_back = convert(dir.path(), &["LOUD.PNG", "--to", "bmp"]);
    assert_eq!(
        read_back.status.code(),
        Some(0),
        "{}",
        stderr_of(&read_back)
    );
    assert!(dir.path().join("LOUD.bmp").is_file());
}

#[test]
fn a_leading_dash_output_name_is_written_through_the_dot_slash_spelling() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "-weird.csv", CSV);
    let output = convert(dir.path(), &["--to", "jsonl", "--", "-weird.csv"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr_of(&output));
    assert_eq!(
        std::fs::read(dir.path().join("-weird.jsonl")).unwrap(),
        JSONL
    );
}

#[test]
fn an_explicit_output_below_a_regular_file_is_refused_and_leaves_it_alone() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "data.csv", CSV);
    write_file(dir.path(), "plain", "kept");
    let output = convert(
        dir.path(),
        &["data.csv", "--to", "jsonl", "-o", "plain/out.jsonl"],
    );
    assert_eq!(output.status.code(), Some(1), "{}", stderr_of(&output));
    assert!(stderr_of(&output).contains("plain"));
    assert_eq!(std::fs::read(dir.path().join("plain")).unwrap(), b"kept");
}

#[test]
fn an_output_dir_that_is_a_file_is_refused_before_converting() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "data.csv", CSV);
    write_file(dir.path(), "plain", "kept");
    let output = convert(
        dir.path(),
        &["data.csv", "--to", "jsonl", "--output-dir", "plain"],
    );
    assert_eq!(output.status.code(), Some(1), "{}", stderr_of(&output));
    assert!(stderr_of(&output).contains("is not a folder"));
    assert_eq!(std::fs::read(dir.path().join("plain")).unwrap(), b"kept");
}

#[cfg(unix)]
#[test]
fn names_holding_double_quotes_and_backslashes_convert() {
    let dir = tempfile::tempdir().unwrap();
    for (input, expected) in [
        ("say \"hi\".csv", "say \"hi\".jsonl"),
        ("back\\slash.csv", "back\\slash.jsonl"),
    ] {
        assert_converts(dir.path(), input, expected);
    }
}

#[cfg(unix)]
#[test]
fn a_dangling_symlink_input_is_a_read_failure_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink("gone.csv", dir.path().join("dangling.csv")).unwrap();
    let output = convert(dir.path(), &["dangling.csv", "--to", "jsonl"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr_of(&output).contains("Could not read 'dangling.csv'"));
    assert!(!dir.path().join("dangling.jsonl").exists());
}

#[cfg(unix)]
#[test]
fn a_linked_input_is_named_after_the_link_not_the_target() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "target.csv", CSV);
    std::os::unix::fs::symlink("target.csv", dir.path().join("alias.csv")).unwrap();
    let output = convert(dir.path(), &["alias.csv", "--to", "jsonl"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr_of(&output));
    assert_eq!(
        std::fs::read(dir.path().join("alias.jsonl")).unwrap(),
        JSONL
    );
    assert!(!dir.path().join("target.jsonl").exists());
}

#[cfg(unix)]
#[test]
fn a_read_only_parent_of_an_explicit_output_is_refused_without_writing() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "data.csv", CSV);
    let locked = dir.path().join("locked");
    std::fs::create_dir(&locked).unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
    if std::fs::write(locked.join("probe"), "").is_ok() {
        return;
    }
    let output = convert(
        dir.path(),
        &["data.csv", "--to", "jsonl", "-o", "locked/out.jsonl"],
    );
    let written = std::fs::read_dir(&locked).unwrap().count();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(output.status.code(), Some(1), "{}", stderr_of(&output));
    assert!(stderr_of(&output).contains("Failed while writing"));
    assert_eq!(written, 0);
}
