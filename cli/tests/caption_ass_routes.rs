use crate::caption_routes::{convert, fixture, notes_of};
use crate::common;

use common::{run_on, run_on_two, stderr_of, stdout_of};
use serde_json::Value;

#[test]
fn an_aegisub_script_converts_to_srt_and_webvtt_with_documented_counts() {
    let dir = tempfile::tempdir().unwrap();
    let srt = dir.path().join("episode.srt");
    let output = run_on_two(&["convert", "--json", "-o"], &srt, fixture("aegisub.ass"));
    assert!(output.status.success(), "{}", stderr_of(&output));
    let notes = notes_of(&output);
    assert_eq!(notes.len(), 14, "{notes:?}");
    assert!(notes.contains(
        &"SRT has no counterpart for karaoke timing tags: 4 left out; the cue text is kept."
            .to_owned()
    ));
    assert!(notes.contains(
        &"SRT has no counterpart for comment events: 1 left out; the cue text is kept.".to_owned()
    ));
    let written = std::fs::read_to_string(&srt).unwrap();
    assert!(written.contains("00:00:01,000 --> 00:00:03,500\nHello, <i>world</i>!\nSecond line"));
    assert!(written.contains("karaoke"));
    assert!(written.starts_with("1\n"));
    let vtt = dir.path().join("episode.vtt");
    let output = run_on_two(&["convert", "--json", "-o"], &vtt, fixture("aegisub.ass"));
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(notes_of(&output).len(), 13);
    assert!(std::fs::read_to_string(&vtt)
        .unwrap()
        .contains("NOTE Timed by the second pass"));
}

#[test]
fn srt_converts_to_ass_and_back_with_the_same_cues() {
    let dir = tempfile::tempdir().unwrap();
    for (name, to) in [("hebrew.srt", "ass"), ("arabic.srt", "ssa")] {
        let scripted = dir.path().join(format!("out.{to}"));
        let first = convert(&[], &fixture(name), &scripted);
        assert!(first.status.success(), "{}", stderr_of(&first));
        let back = dir.path().join("back.srt");
        let second = convert(&["--overwrite"], &scripted, &back);
        assert!(second.status.success(), "{}", stderr_of(&second));
        let original = iqleb_srt(&std::fs::read_to_string(fixture(name)).unwrap());
        let returned = iqleb_srt(&std::fs::read_to_string(&back).unwrap());
        assert_eq!(returned, original, "{name}");
    }
}

fn iqleb_srt(text: &str) -> Vec<String> {
    text.lines()
        .filter(|line| !line.trim().is_empty() && !line.bytes().all(|byte| byte.is_ascii_digit()))
        .map(str::to_owned)
        .collect()
}

#[test]
fn rounding_to_centiseconds_is_reported_and_refused_under_fail_on_loss() {
    let dir = tempfile::tempdir().unwrap();
    let source = common::write_file(
        dir.path(),
        "odd.srt",
        "1\n00:00:01,004 --> 00:00:02,000\na\n",
    );
    let output = run_on_two(
        &["convert", "--json", "-o"],
        dir.path().join("odd.ass"),
        &source,
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(
        notes_of(&output),
        ["ASS keeps times to the centisecond: 1 cue had a time rounded to the nearest centisecond."]
    );
    let strict = convert(&["--fail-on-loss"], &source, &dir.path().join("strict.ass"));
    assert!(!strict.status.success());
    assert!(
        stderr_of(&strict).contains("captionTimesRounded"),
        "{}",
        stderr_of(&strict)
    );
    assert!(!dir.path().join("strict.ass").exists());
}

#[test]
fn ass_to_ass_needs_an_explicit_input_encoding_and_a_malformed_format_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let plain = convert(&[], &fixture("legacy.ssa"), &dir.path().join("copy.ssa"));
    assert!(!plain.status.success());
    assert!(!dir.path().join("copy.ssa").exists());
    let rewritten = convert(
        &["--input-encoding", "utf-8"],
        &fixture("legacy.ssa"),
        &dir.path().join("copy.ssa"),
    );
    assert!(rewritten.status.success(), "{}", stderr_of(&rewritten));
    assert!(std::fs::read_to_string(dir.path().join("copy.ssa"))
        .unwrap()
        .contains("[V4 Styles]"));
    let broken = common::write_file(
        dir.path(),
        "broken.ass",
        "[Events]\nFormat: Start, Text, End\nDialogue: 0:00:01.00,a,0:00:02.00\n",
    );
    let refused = convert(&[], &broken, &dir.path().join("broken.srt"));
    assert!(!refused.status.success());
    assert!(
        stderr_of(&refused).contains("Text is not the last field"),
        "{}",
        stderr_of(&refused)
    );
    assert!(!dir.path().join("broken.srt").exists());
}

#[test]
fn inspect_reports_ass_cues_span_and_construct_counts() {
    let output = run_on(&["inspect", "--json"], fixture("aegisub.ass"));
    assert!(output.status.success(), "{}", stderr_of(&output));
    let info: Value = serde_json::from_str(&stdout_of(&output)).unwrap();
    let subtitle = &info["subtitle"];
    assert_eq!(subtitle["cues"], 7);
    assert_eq!(subtitle["firstMs"], 1000);
    assert_eq!(subtitle["lastMs"], 22000);
    let karaoke = subtitle["markup"]
        .as_array()
        .unwrap()
        .iter()
        .find(|count| count["key"] == "karaoke")
        .unwrap();
    assert_eq!(karaoke["count"], 4);
}
