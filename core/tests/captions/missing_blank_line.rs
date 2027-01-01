use iqleb_core::subtitle::{parse_srt, parse_vtt, CaptionError, Construct};

use super::support::{count, timed};

fn hello_and_world() -> Vec<(u64, u64, String)> {
    vec![
        (1_000, 2_000, "Hello".to_owned()),
        (3_000, 4_000, "World".to_owned()),
    ]
}

#[test]
fn an_srt_timing_line_starts_a_new_cue_without_a_blank_line_before_it() {
    for ending in ["\n", "\r\n", "\r"] {
        for number in ["2\n", " 2 \n", ""] {
            let source = format!(
                "1\n00:00:01,000 --> 00:00:02,000\nHello\n{number}00:00:03,000 --> 00:00:04,000\nWorld\n"
            )
            .replace('\n', ending);

            let captions = parse_srt(&source).unwrap();

            assert_eq!(timed(&captions), hello_and_world(), "{source:?}");
        }
    }
}

#[test]
fn a_webvtt_timing_line_starts_a_new_cue_without_a_blank_line_before_it() {
    for (number, ids) in [("2\n", 1), ("", 0)] {
        let captions = parse_vtt(&format!(
            "WEBVTT\n\n00:01.000 --> 00:02.000\nHello\n{number}00:03.000 --> 00:04.000 align:start line:0\nWorld\n"
        ))
        .unwrap();

        assert_eq!(timed(&captions), hello_and_world(), "{number:?}");
        assert_eq!(count(&captions, Construct::CueId), ids);
        assert_eq!(count(&captions, Construct::CueSettings), 1);
    }
}

#[test]
fn a_run_of_cues_without_blank_lines_keeps_every_cue_also_one_without_text() {
    let captions = parse_srt(
        "1\n00:00:01,000 --> 00:00:02,000\n2\n00:00:03,000 --> 00:00:04,000 X1:10 Y1:20\n1984\nwas a year\n00:00:05,000 --> 00:00:06,000\nend\n",
    )
    .unwrap();

    assert_eq!(
        timed(&captions),
        [
            (1_000, 2_000, String::new()),
            (3_000, 4_000, "1984\nwas a year".to_owned()),
            (5_000, 6_000, "end".to_owned()),
        ]
    );
    assert_eq!(count(&captions, Construct::Coordinates), 1);
}

#[test]
fn a_first_cue_with_odd_text_after_its_times_does_not_take_in_the_next_cue() {
    let srt = parse_srt(
        "1\n00:00:01,000 --> 00:00:02,000 odd\nHello\n2\n00:00:03,000 --> 00:00:04,000\nWorld\n",
    )
    .unwrap();
    let vtt = parse_vtt(
        "WEBVTT\n\n00:01.000 --> 00:02.000 odd\nHello\n2\n00:03.000 --> 00:04.000\nWorld\n",
    )
    .unwrap();

    assert_eq!(timed(&srt), hello_and_world());
    assert_eq!(timed(&vtt), hello_and_world());
}

#[test]
fn text_that_is_not_a_full_timing_line_stays_text() {
    for line in [
        "2",
        "a --> b",
        "00:00:03,000 -->",
        "00:00:03,000 --> 00:00:04",
        "00:00:03,000 --> 00:00:04,000 is a timing line",
        "see 00:00:03,000 --> 00:00:04,000",
    ] {
        let body = format!("Hello\n{line}\nWorld");
        let srt = parse_srt(&format!("1\n00:00:01,000 --> 00:00:02,000\n{body}\n")).unwrap();
        assert_eq!(timed(&srt), [(1_000, 2_000, body.clone())]);

        let body = body.replace(',', ".");
        let vtt = parse_vtt(&format!("WEBVTT\n\n00:01.000 --> 00:02.000\n{body}\n")).unwrap();
        assert_eq!(timed(&vtt), [(1_000, 2_000, body)]);
    }
}

#[test]
fn a_commented_out_webvtt_cue_is_not_brought_back() {
    let captions = parse_vtt(
        "WEBVTT\n\nNOTE\n00:01.000 --> 00:02.000\nHello\n00:03.000 --> 00:04.000\nWorld\n",
    )
    .unwrap();

    assert_eq!(timed(&captions), []);
    assert_eq!(count(&captions, Construct::NoteBlock), 1);
}

#[test]
fn a_refusal_after_a_recovered_cue_names_the_line_of_the_file() {
    let error = parse_srt(
        "1\n00:00:01,000 --> 00:00:02,000\nHello\n2\n00:00:03,000 --> 00:00:04,000\nWorld\n\n3\nno timing\n",
    )
    .unwrap_err();

    assert_eq!(error, CaptionError::MissingTiming { line: 8 });
}

#[test]
fn a_line_of_spaces_before_a_webvtt_timing_line_stays_in_the_cue_above_and_is_no_id() {
    let captions =
        parse_vtt("WEBVTT\n\n00:01.000 --> 00:02.000\nHello\n  \n00:03.000 --> 00:04.000\nWorld\n")
            .unwrap();

    assert_eq!(count(&captions, Construct::CueId), 0);
    assert_eq!(
        timed(&captions),
        [
            (1_000, 2_000, "Hello\n  ".to_owned()),
            (3_000, 4_000, "World".to_owned())
        ]
    );
}
