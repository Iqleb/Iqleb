use std::path::{Path, PathBuf};

use crate::common;

use common::{core_fixture, iqleb, stderr_of, stdout_of};
use serde_json::Value;

pub(crate) fn fixture(name: &str) -> PathBuf {
    core_fixture("captions").join(name)
}

pub(crate) fn convert(args: &[&str], input: &Path, output: &Path) -> std::process::Output {
    iqleb()
        .arg("convert")
        .args(args)
        .arg("-o")
        .arg(output)
        .arg(input)
        .output()
        .unwrap()
}

#[test]
fn srt_to_webvtt_to_srt_is_byte_identical_for_every_utf8_fixture() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["basic.srt", "arabic.srt", "hebrew.srt"] {
        let vtt = dir.path().join("out.vtt");
        let back = dir.path().join("back.srt");
        let first = convert(&[], &fixture(name), &vtt);
        assert!(first.status.success(), "{}", stderr_of(&first));
        assert!(std::fs::read_to_string(&vtt)
            .unwrap()
            .starts_with("WEBVTT\n\n"));
        let second = convert(&[], &vtt, &back);
        assert!(second.status.success(), "{}", stderr_of(&second));
        assert_eq!(
            std::fs::read(&back).unwrap(),
            std::fs::read(fixture(name)).unwrap(),
            "{name}"
        );
        std::fs::remove_file(&vtt).unwrap();
        std::fs::remove_file(&back).unwrap();
    }
}

#[test]
fn a_windows_1256_srt_converts_with_its_input_encoding_and_returns_as_utf8() {
    let dir = tempfile::tempdir().unwrap();
    let vtt = dir.path().join("arabic.vtt");
    let back = dir.path().join("arabic.srt");
    let output = convert(
        &["--input-encoding", "windows-1256"],
        &fixture("arabic-windows-1256.srt"),
        &vtt,
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(
        stdout_of(&output).contains("(3 cues)"),
        "{}",
        stdout_of(&output)
    );
    assert!(convert(&[], &vtt, &back).status.success());
    assert_eq!(
        std::fs::read(&back).unwrap(),
        std::fs::read(fixture("arabic.srt")).unwrap()
    );
}

#[test]
fn webvtt_constructs_without_an_srt_counterpart_are_reported_with_counts() {
    let dir = tempfile::tempdir().unwrap();
    let srt = dir.path().join("features.srt");
    let output = iqleb()
        .args(["convert", "--json", "-o"])
        .arg(&srt)
        .arg(fixture("features.vtt"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", stderr_of(&output));
    let report: Value = serde_json::from_str(&stdout_of(&output)).unwrap();
    let notes: Vec<&str> = report["results"][0]["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|note| note.as_str().unwrap())
        .collect();
    assert_eq!(notes.len(), 12, "{notes:?}");
    assert!(notes.contains(
        &"SRT has no counterpart for voice spans (<v>): 1 left out; the cue text is kept."
    ));
    assert!(notes.contains(
        &"SRT has no counterpart for header lines after WEBVTT: 2 left out; the cue text is kept."
    ));
    assert!(std::fs::read_to_string(&srt)
        .unwrap()
        .contains("Hello & welcome"));
}

#[test]
fn fail_on_loss_refuses_a_webvtt_file_with_dropped_constructs_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let srt = dir.path().join("features.srt");
    let output = convert(&["--fail-on-loss"], &fixture("features.vtt"), &srt);
    assert!(!output.status.success());
    assert!(
        stderr_of(&output).contains("captionConstructsDropped"),
        "{}",
        stderr_of(&output)
    );
    assert!(!srt.exists());
    let clean = convert(
        &["--fail-on-loss"],
        &fixture("basic.srt"),
        &dir.path().join("basic.vtt"),
    );
    assert!(clean.status.success(), "{}", stderr_of(&clean));
}

#[test]
fn same_format_conversion_and_a_time_beyond_srt_range_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let same = convert(&[], &fixture("basic.srt"), &dir.path().join("copy.srt"));
    assert!(!same.status.success());
    let late = common::write_file(
        dir.path(),
        "late.vtt",
        "WEBVTT\n\n99:59:59.000 --> 100:00:00.000\nlate\n",
    );
    let refused = convert(&[], &late, &dir.path().join("late.srt"));
    assert!(!refused.status.success());
    assert!(
        stderr_of(&refused).contains("beyond 99:59:59,999"),
        "{}",
        stderr_of(&refused)
    );
    assert!(!dir.path().join("late.srt").exists());
}

#[test]
fn inspect_reports_cues_span_encoding_and_markup_counts() {
    let output = iqleb()
        .args(["inspect", "--json"])
        .arg(fixture("features.vtt"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", stderr_of(&output));
    let info: Value = serde_json::from_str(&stdout_of(&output)).unwrap();
    let subtitle = &info["subtitle"];
    assert_eq!(info["family"], "subtitle");
    assert_eq!(subtitle["cues"], 3);
    assert_eq!(subtitle["firstMs"], 1000);
    assert_eq!(subtitle["lastMs"], 6000);
    assert_eq!(subtitle["encoding"], "utf-8");
    let voice = subtitle["markup"]
        .as_array()
        .unwrap()
        .iter()
        .find(|count| count["key"] == "voice-span")
        .unwrap();
    assert_eq!(voice["count"], 1);
    let text = iqleb()
        .arg("inspect")
        .args(["--input-encoding", "windows-1256"])
        .arg(fixture("arabic-windows-1256.srt"))
        .output()
        .unwrap();
    assert!(text.status.success(), "{}", stderr_of(&text));
    let shown = stdout_of(&text);
    assert!(shown.contains("cues:     3"), "{shown}");
    assert!(
        shown.contains("span:     00:00:00.500 – 00:00:06.000"),
        "{shown}"
    );
    assert!(shown.contains("encoding: windows-1256"), "{shown}");
}

fn names(names: &[&str]) -> Vec<Value> {
    names.iter().map(|name| Value::from(*name)).collect()
}

#[test]
fn formats_lists_exactly_the_caption_routes() {
    let output = iqleb().args(["formats", "--json"]).output().unwrap();
    assert!(output.status.success());
    let catalog = stdout_of(&output);
    let routes: Vec<(String, Vec<Value>)> = serde_json::from_str::<Value>(&catalog).unwrap()
        ["formats"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|format| format["family"] == "subtitle")
        .map(|format| {
            (
                format["format"].as_str().unwrap().to_owned(),
                format["allowedOutputs"].as_array().unwrap().clone(),
            )
        })
        .collect();
    let to = |from: &str, targets: &[&str]| (from.to_owned(), names(targets));
    assert_eq!(
        routes,
        [
            to(
                "ass",
                &[
                    "plain-text",
                    "srt",
                    "vtt",
                    "ass",
                    "ssa",
                    "ttml",
                    "sbv",
                    "microdvd"
                ]
            ),
            to("lrc", &["plain-text", "srt", "vtt"]),
            to(
                "microdvd",
                &["plain-text", "srt", "vtt", "ass", "ssa", "ttml", "sbv"]
            ),
            to(
                "sbv",
                &["plain-text", "srt", "vtt", "ass", "ssa", "ttml", "microdvd"]
            ),
            to(
                "srt",
                &[
                    "plain-text",
                    "vtt",
                    "ass",
                    "ssa",
                    "lrc",
                    "ttml",
                    "sbv",
                    "microdvd"
                ]
            ),
            to(
                "ssa",
                &[
                    "plain-text",
                    "srt",
                    "vtt",
                    "ass",
                    "ssa",
                    "ttml",
                    "sbv",
                    "microdvd"
                ]
            ),
            to(
                "ttml",
                &["plain-text", "srt", "vtt", "ass", "ssa", "sbv", "microdvd"]
            ),
            to(
                "vtt",
                &[
                    "plain-text",
                    "srt",
                    "ass",
                    "ssa",
                    "lrc",
                    "ttml",
                    "sbv",
                    "microdvd"
                ]
            ),
        ]
    );
}

pub(crate) fn notes_of(output: &std::process::Output) -> Vec<String> {
    let report: Value = serde_json::from_str(&stdout_of(output)).unwrap();
    report["results"][0]["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|note| note.as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn an_lrc_file_converts_to_srt_and_webvtt_and_reports_its_end_time_rule_and_left_out_tags() {
    let dir = tempfile::tempdir().unwrap();
    let srt = dir.path().join("multi.srt");
    let output = iqleb()
        .args(["convert", "--json", "-o"])
        .arg(&srt)
        .arg(fixture("multi.lrc"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", stderr_of(&output));
    let notes = notes_of(&output);
    assert!(notes.contains(
        &"SRT has no counterpart for ID tags such as [ti:] and [ar:]: 5 left out; the cue text is kept."
            .to_owned()
    ));
    assert!(notes.contains(
        &"LRC cues have a start only: each one ends where the next later cue starts, and the last one lasts 5 seconds."
            .to_owned()
    ));
    assert!(std::fs::read_to_string(&srt)
        .unwrap()
        .ends_with("6\n00:00:40,000 --> 00:00:45,000\nGood night\n"));
    let vtt = dir.path().join("multi.vtt");
    assert!(convert(&[], &fixture("multi.lrc"), &vtt).status.success());
    assert!(std::fs::read_to_string(&vtt)
        .unwrap()
        .starts_with("WEBVTT\n\n00:00:05.000 --> 00:00:10.500\nSleep, little one\n"));
}

#[test]
fn srt_and_webvtt_convert_to_lrc_and_report_end_times_and_joined_lines() {
    let dir = tempfile::tempdir().unwrap();
    let lrc = dir.path().join("basic.lrc");
    let output = iqleb()
        .args(["convert", "--json", "--to", "lrc", "-o"])
        .arg(&lrc)
        .arg(fixture("basic.srt"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", stderr_of(&output));
    let notes = notes_of(&output);
    assert!(notes.contains(
        &"LRC has no counterpart for cue end times: 3 left out; the cue text is kept.".to_owned()
    ));
    assert!(notes.contains(
        &"LRC has no counterpart for line breaks inside a cue: 2 left out; the cue text is kept."
            .to_owned()
    ));
    let written = std::fs::read_to_string(&lrc).unwrap();
    assert!(
        written.starts_with("[00:01.00]Hello, world.\n"),
        "{written}"
    );
    let vtt_to_lrc = dir.path().join("features.lrc");
    assert!(convert(&[], &fixture("features.vtt"), &vtt_to_lrc)
        .status
        .success());
    let refused = convert(
        &["--fail-on-loss"],
        &fixture("basic.srt"),
        &dir.path().join("strict.lrc"),
    );
    assert!(!refused.status.success());
    assert!(stderr_of(&refused).contains("captionConstructsDropped"));
}

#[test]
fn gbk_and_big5_lyrics_convert_with_their_input_encoding_and_arabic_lyrics_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    for (name, args, expected) in [
        ("chinese-gbk.lrc", "gbk", "你问我爱你有多深"),
        ("chinese-big5.lrc", "big5", "你問我愛你有多深"),
    ] {
        let srt = dir.path().join("out.srt");
        let output = convert(&["--input-encoding", args], &fixture(name), &srt);
        assert!(output.status.success(), "{name}: {}", stderr_of(&output));
        assert!(std::fs::read_to_string(&srt).unwrap().contains(expected));
        std::fs::remove_file(&srt).unwrap();
    }
    let undeclared = convert(&[], &fixture("chinese-gbk.lrc"), &dir.path().join("x.srt"));
    assert!(!undeclared.status.success());
    let vtt = dir.path().join("arabic.vtt");
    let back = dir.path().join("arabic.lrc");
    assert!(convert(&[], &fixture("arabic.lrc"), &vtt).status.success());
    assert!(convert(&[], &vtt, &back).status.success());
    assert_eq!(
        std::fs::read_to_string(&back).unwrap(),
        "[00:01.00]مرحبا بالعالم\n[00:04.50]\u{200F}أهلا وسهلا\u{200F}\n[00:08.00]شكرا لكم\n"
    );
}

#[test]
fn a_malformed_lrc_timestamp_is_refused_with_its_line_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let bad = common::write_file(dir.path(), "bad.lrc", "[00:01.00]ok\n[00:99.00]late\n");
    let output = convert(&[], &bad, &dir.path().join("bad.srt"));
    assert!(!output.status.success());
    assert!(
        stderr_of(&output).contains("line 2"),
        "{}",
        stderr_of(&output)
    );
    assert!(!dir.path().join("bad.srt").exists());
}

#[test]
fn inspect_shows_the_tags_and_blank_timestamps_of_an_lrc_file() {
    let output = iqleb()
        .args(["inspect", "--json"])
        .arg(fixture("multi.lrc"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", stderr_of(&output));
    let info: Value = serde_json::from_str(&stdout_of(&output)).unwrap();
    assert_eq!(info["subtitle"]["cues"], 6);
    assert_eq!(info["subtitle"]["firstMs"], 5000);
    assert_eq!(info["subtitle"]["lastMs"], 45000);
    let keys: Vec<&str> = info["subtitle"]["markup"]
        .as_array()
        .unwrap()
        .iter()
        .map(|count| count["key"].as_str().unwrap())
        .collect();
    assert_eq!(keys, ["id-tag", "silence-marker"]);
}
