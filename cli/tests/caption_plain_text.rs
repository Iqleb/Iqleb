use std::path::{Path, PathBuf};

use crate::common::{core_fixture, iqleb, run_on_two, stderr_of, write_file};
use serde_json::Value;

fn fixture(name: &str) -> PathBuf {
    core_fixture("captions").join(name)
}

fn to_plain_text(args: &[&str], input: &Path, output: &Path) -> std::process::Output {
    iqleb()
        .args(["convert", "--to", "plain-text"])
        .args(args)
        .arg("-o")
        .arg(output)
        .arg(input)
        .output()
        .unwrap()
}

#[test]
fn caption_files_write_only_the_spoken_text_to_txt() {
    let dir = tempfile::tempdir().unwrap();
    for (name, expected) in [
        (
            "hebrew.srt",
            "שלום עולם\n\n\u{200F}גרסה 2.0 זמינה\u{200E}\n",
        ),
        ("cjk.srt", "你好，世界\n\nこんにちは\n안녕하세요\n"),
        (
            "features.vtt",
            "Hello & welcome\n\nShout quiet مرحبا\n\n漢kan word later \u{200E}x\u{200F}\n",
        ),
        ("legacy.ssa", "Old format\nline two\n\nTop\n"),
        (
            "arabic.ass",
            "\u{200F}\u{200F}مرحبا بالعالم\u{200F}\n\n\u{202B}שלום עולם\u{202C}\nمرحبا\n",
        ),
        (
            "aegisub.ass",
            "Hello, world!\nSecond line\n\nBold and underlined text\n\nEXIT\n\nkaraoke\n\nFading in and out\n\nAnimatedReset\nSoft break\n\nHello, commas, in the text\n",
        ),
    ] {
        let out = dir.path().join("out.txt");
        let run = to_plain_text(&[], &fixture(name), &out);
        assert!(run.status.success(), "{name}: {}", stderr_of(&run));
        assert_eq!(std::fs::read(&out).unwrap(), expected.as_bytes(), "{name}");
        std::fs::remove_file(&out).unwrap();
    }
}

fn json_notes(input: &Path, output: &Path) -> Vec<String> {
    let run = run_on_two(
        &["convert", "--json", "--to", "plain-text", "-o"],
        output,
        input,
    );
    assert!(run.status.success(), "{}", stderr_of(&run));
    let report: Value = serde_json::from_slice(&run.stdout).unwrap();
    report["results"][0]["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|note| note.as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn the_report_counts_each_removed_construct() {
    let dir = tempfile::tempdir().unwrap();
    let notes = json_notes(&fixture("features.vtt"), &dir.path().join("features.txt"));
    assert_eq!(notes.len(), 13, "{notes:?}");
    for construct in ["voice spans (<v>)", "italic spans (<i>)"] {
        let note = format!(
            "Plain text has no counterpart for {construct}: 1 left out; the cue text is kept."
        );
        assert!(notes.contains(&note), "{note}");
    }
}

#[test]
fn a_blank_srt_writes_an_empty_file_with_a_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "blank.srt", "\n\n");
    let out = dir.path().join("blank.txt");
    let notes = json_notes(&input, &out);
    assert_eq!(std::fs::read(&out).unwrap(), b"");
    assert_eq!(
        notes[0],
        "The captions hold no cue text; the output is empty."
    );
}

#[test]
fn fail_on_loss_refuses_a_file_with_removed_constructs_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("basic.txt");
    let run = to_plain_text(&["--fail-on-loss"], &fixture("basic.srt"), &out);
    assert!(!run.status.success());
    assert!(
        stderr_of(&run).contains("captionConstructsDropped"),
        "{}",
        stderr_of(&run)
    );
    assert!(!out.exists());
}

#[test]
fn an_ass_file_reports_what_plain_text_cannot_carry_and_fail_on_loss_refuses_it() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("legacy.txt");
    let notes = json_notes(&fixture("legacy.ssa"), &out);
    assert_eq!(notes.len(), 4, "{notes:?}");
    let styles =
        "Plain text has no counterpart for style definitions: 1 left out; the cue text is kept.";
    assert!(notes.iter().any(|note| note == styles), "{notes:?}");
    std::fs::remove_file(&out).unwrap();
    let run = to_plain_text(&["--fail-on-loss"], &fixture("legacy.ssa"), &out);
    assert!(!run.status.success());
    assert!(!out.exists());
}
