use iqleb_core::subtitle::{parse_srt, CaptionError, Construct, Span};

use super::support::{count, italic, text};

#[test]
fn reads_numbered_cues_with_millisecond_timings_and_multi_line_text() {
    let captions = parse_srt(
        "1\n00:00:01,000 --> 00:00:02,500\n<i>Hi</i>\n\n2\n01:02:03,004 --> 99:59:59,999\nline one\nline two\n",
    )
    .unwrap();
    assert_eq!(captions.cues.len(), 2);
    assert_eq!(captions.cues[0].start, 1_000);
    assert_eq!(captions.cues[0].end, 2_500);
    assert_eq!(captions.cues[0].spans, italic("Hi"));
    assert_eq!(captions.cues[1].start, 3_723_004);
    assert_eq!(captions.cues[1].end, 359_999_999);
    assert_eq!(text(&captions.cues[1].spans), "line one\nline two");
}

#[test]
fn accepts_crlf_and_cr_line_endings_extra_blank_lines_and_a_missing_number() {
    let captions = parse_srt(
        "\r\n\r\n1\r\n00:00:01,000 --> 00:00:02,000\r\nA\r\n\r\n\r\n00:00:03.000 --> 00:00:04,000\rB\r",
    )
    .unwrap();
    assert_eq!(captions.cues.len(), 2);
    assert_eq!(text(&captions.cues[0].spans), "A");
    assert_eq!(captions.cues[1].start, 3_000);
    assert_eq!(text(&captions.cues[1].spans), "B");
}

#[test]
fn a_block_without_a_timing_line_is_refused_with_its_line() {
    let error =
        parse_srt("1\n00:00:01,000 --> 00:00:02,000\nA\n\n2\nno timing here\n").unwrap_err();
    assert_eq!(error, CaptionError::MissingTiming { line: 5 });
}

#[test]
fn timestamps_beyond_two_hour_digits_or_with_bad_fields_are_refused() {
    for line in [
        "100:00:00,000 --> 100:00:01,000",
        "00:60:00,000 --> 00:61:00,000",
        "00:00:01,00 --> 00:00:02,000",
        "00:00:01 --> 00:00:02,000",
        "00:00:00:01,000 --> 00:00:02,000",
        "00:00:01,000 -> 00:00:02,000x",
    ] {
        let error = parse_srt(&format!("1\n{line}\nA\n")).unwrap_err();
        assert!(
            matches!(
                error,
                CaptionError::BadTiming { line: 2, .. } | CaptionError::MissingTiming { line: 1 }
            ),
            "{line}: {error:?}"
        );
    }
}

#[test]
fn position_tags_font_tags_and_coordinates_are_counted_and_the_text_kept() {
    let captions = parse_srt(
        "1\n00:00:01,000 --> 00:00:02,000 X1:10 X2:20 Y1:30 Y2:40\n{\\an8}<font color=\"red\">Top</font> {not a tag} <Narrator>\n",
    )
    .unwrap();
    assert_eq!(count(&captions, Construct::PositionTag), 1);
    assert_eq!(count(&captions, Construct::FontTag), 1);
    assert_eq!(count(&captions, Construct::Coordinates), 1);
    assert_eq!(
        captions.cues[0].spans,
        vec![Span::Text("Top {not a tag} <Narrator>".into())]
    );
}

#[test]
fn a_lone_angle_bracket_with_no_closing_one_is_kept_as_text() {
    let captions = parse_srt("1\n00:00:01,000 --> 00:00:02,000\nx < y\n").unwrap();
    assert_eq!(captions.cues[0].spans, vec![Span::Text("x < y".into())]);
}
