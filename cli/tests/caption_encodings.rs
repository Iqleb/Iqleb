use std::path::PathBuf;

use crate::caption_routes::convert;
use crate::common;

use common::{core_fixture, iqleb, stderr_of};

fn encoded(name: &str) -> PathBuf {
    core_fixture("captions/encodings").join(name)
}

#[test]
fn each_legacy_fixture_converts_to_the_webvtt_of_its_utf8_original() {
    let dir = tempfile::tempdir().unwrap();
    for (language, name, encoding) in [
        ("arabic", "windows-1256", "windows-1256"),
        ("arabic", "iso-8859-6", "iso-8859-6"),
        ("hebrew", "windows-1255", "windows-1255"),
        ("western", "windows-1252", "windows-1252"),
    ] {
        let expected = dir.path().join("expected.vtt");
        let actual = dir.path().join("actual.vtt");
        let first = convert(&[], &encoded(&format!("{language}.srt")), &expected);
        assert!(first.status.success(), "{}", stderr_of(&first));
        let second = convert(
            &["--input-encoding", encoding],
            &encoded(&format!("{language}-{name}.srt")),
            &actual,
        );
        assert!(second.status.success(), "{name}: {}", stderr_of(&second));
        assert_eq!(
            std::fs::read(&actual).unwrap(),
            std::fs::read(&expected).unwrap(),
            "{name}"
        );
        std::fs::remove_file(&expected).unwrap();
        std::fs::remove_file(&actual).unwrap();
    }
}

#[test]
fn an_undeclared_windows_1256_or_1252_fixture_converts_like_its_utf8_original() {
    let dir = tempfile::tempdir().unwrap();
    for (language, name, encoding) in [
        ("arabic", "windows-1256", "Windows-1256"),
        ("western", "windows-1252", "Windows-1252"),
    ] {
        let expected = dir.path().join("expected.vtt");
        let actual = dir.path().join("actual.vtt");
        let first = convert(
            &["--overwrite"],
            &encoded(&format!("{language}.srt")),
            &expected,
        );
        assert!(first.status.success(), "{}", stderr_of(&first));
        let second = convert(
            &["--overwrite"],
            &encoded(&format!("{language}-{name}.srt")),
            &actual,
        );
        assert!(second.status.success(), "{name}: {}", stderr_of(&second));
        let note = format!("is read as {encoding}");
        assert!(stderr_of(&second).contains(&note), "{}", stderr_of(&second));
        assert_eq!(
            std::fs::read(&actual).unwrap(),
            std::fs::read(&expected).unwrap(),
            "{name}"
        );
    }
}

#[test]
fn an_undeclared_legacy_file_is_refused_with_the_option_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    for name in [
        "arabic-iso-8859-6.srt",
        "hebrew-windows-1255.srt",
        "chinese-gbk.srt",
    ] {
        let out = dir.path().join("out.vtt");
        let output = convert(&[], &encoded(name), &out);
        assert!(!output.status.success(), "{name}");
        let message = stderr_of(&output);
        assert!(message.contains("--input-encoding"), "{name}: {message}");
        assert!(message.contains("line 3"), "{name}: {message}");
        assert!(!out.exists(), "{name}");
    }
}

#[test]
fn gbk_is_an_input_encoding_and_the_option_is_not_named_encoding() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.vtt");
    let refused = convert(
        &["--encoding=windows-1256"],
        &encoded("chinese-gbk.srt"),
        &out,
    );
    assert!(!refused.status.success());
    assert!(!out.exists());
    let output = convert(&["--input-encoding=gbk"], &encoded("chinese-gbk.srt"), &out);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(out.exists());
}

#[test]
fn inspect_reports_the_declared_encoding_of_a_legacy_caption_file() {
    let output = iqleb()
        .args(["inspect", "--input-encoding", "windows-1255"])
        .arg(encoded("hebrew-windows-1255.srt"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", stderr_of(&output));
    let text = String::from_utf8_lossy(&output.stdout).to_lowercase();
    assert!(text.contains("windows-1255"), "{text}");
}
