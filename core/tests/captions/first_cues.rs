use iqleb_core::{inspect, MAX_CUE_PREVIEW_CHARS, MAX_FIRST_CUES};

use super::support::fixture;

fn srt(cues: usize, text: &str) -> String {
    (0..cues)
        .map(|cue| {
            format!(
                "{}\n00:00:{:02},000 --> 00:00:{:02},500\n{text}\n\n",
                cue + 1,
                cue,
                cue
            )
        })
        .collect()
}

#[test]
fn the_first_cues_carry_times_text_and_italics() {
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("two.srt");
    std::fs::write(
        &input,
        "1\n00:00:01,000 --> 00:00:02,500\nplain\nline\n\n2\n00:00:03,000 --> 00:00:04,000\n<i>slanted</i>\n",
    )
    .unwrap();
    let cues = inspect(&input, None).unwrap().subtitle.unwrap().first_cues;
    assert_eq!(cues.len(), 2);
    assert_eq!((cues[0].start_ms, cues[0].end_ms), (1_000, 2_500));
    assert_eq!(cues[0].text, "plain\nline");
    assert!(!cues[0].italic);
    assert_eq!(cues[1].text, "slanted");
    assert!(cues[1].italic);
}

#[test]
fn the_list_stops_at_its_bound_and_long_text_is_cut() {
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("many.srt");
    let long = "é".repeat(MAX_CUE_PREVIEW_CHARS + 40);
    std::fs::write(&input, srt(MAX_FIRST_CUES + 5, &long)).unwrap();
    let subtitle = inspect(&input, None).unwrap().subtitle.unwrap();
    assert_eq!(subtitle.cues, MAX_FIRST_CUES + 5);
    assert_eq!(subtitle.first_cues.len(), 10);
    for cue in &subtitle.first_cues {
        assert_eq!(cue.text.chars().count(), MAX_CUE_PREVIEW_CHARS);
    }
}

#[test]
fn every_fixture_previews_at_most_the_bound() {
    for name in ["basic.srt", "features.vtt", "aegisub.ass", "enhanced.lrc"] {
        let subtitle = inspect(&fixture(name), None).unwrap().subtitle.unwrap();
        assert_eq!(
            subtitle.first_cues.len(),
            subtitle.cues.min(MAX_FIRST_CUES),
            "{name}"
        );
    }
}
