use iqleb_core::subtitle::{
    parse_lrc, CaptionError, Construct, LRC_LAST_CUE_MS, MAX_LRC_LINE_BYTES,
};

use super::support::{count, fixture_text, text, timed};

#[test]
fn several_timestamps_on_one_line_become_several_cues_each_ending_where_the_next_starts() {
    let captions = parse_lrc(&fixture_text("multi.lrc")).unwrap();
    assert_eq!(
        timed(&captions),
        [
            (5000, 10500, "Sleep, little one".to_owned()),
            (10500, 15000, "Moon is high".to_owned()),
            (15000, 20250, "Hush now".to_owned()),
            (25000, 35000, "Stars are bright".to_owned()),
            (35000, 40000, "Hush now".to_owned()),
            (40000, 40000 + LRC_LAST_CUE_MS, "Good night".to_owned()),
        ]
    );
}

#[test]
fn id_tags_are_kept_as_metadata_and_counted_and_a_blank_timestamp_ends_the_line_before_it() {
    let captions = parse_lrc(&fixture_text("multi.lrc")).unwrap();
    assert_eq!(
        captions.metadata,
        [
            ("ti".to_owned(), "Lullaby".to_owned()),
            ("ar".to_owned(), "Amina".to_owned()),
            ("al".to_owned(), "Night".to_owned()),
            ("by".to_owned(), "tester".to_owned()),
            ("length".to_owned(), "01:00".to_owned()),
        ]
    );
    assert_eq!(count(&captions, Construct::IdTag), 5);
    assert_eq!(count(&captions, Construct::SilenceMarker), 1);
    assert_eq!(captions.cues.len(), 6);
}

#[test]
fn cues_sharing_a_start_share_an_end() {
    let captions = parse_lrc("[00:01.00]one\n[00:01.00]uno\n[00:03.00]two\n").unwrap();
    assert_eq!(
        timed(&captions),
        [
            (1000, 3000, "one".to_owned()),
            (1000, 3000, "uno".to_owned()),
            (3000, 8000, "two".to_owned()),
        ]
    );
}

#[test]
fn a_positive_offset_moves_every_time_earlier_and_a_time_before_zero_starts_at_zero() {
    let captions = parse_lrc(&fixture_text("offset.lrc")).unwrap();
    assert_eq!(captions.offset, Some(500));
    assert_eq!(captions.clamped, 1);
    assert_eq!(
        timed(&captions),
        [
            (0, 700, "early".to_owned()),
            (700, 2500, "first".to_owned()),
            (2500, 7500, "second".to_owned()),
        ]
    );
    let later = parse_lrc("[offset:-250]\n[00:01.00]a\n").unwrap();
    assert_eq!(later.cues[0].start, 1250);
}

#[test]
fn enhanced_word_timestamps_are_counted_and_dropped_from_the_text() {
    let captions = parse_lrc(&fixture_text("enhanced.lrc")).unwrap();
    assert_eq!(
        timed(&captions),
        [
            (12000, 15000, "Hello wide world".to_owned()),
            (15000, 20000, "Again".to_owned()),
        ]
    );
    assert_eq!(count(&captions, Construct::WordTimestamp), 4);
}

#[test]
fn timestamps_take_one_to_three_fraction_digits_or_none() {
    let captions =
        parse_lrc("[1:02.5]a\n[01:02.50]b\n[01:02.500]c\n[01:02]d\n[100:00.07]e\n").unwrap();
    let starts: Vec<u64> = captions.cues.iter().map(|cue| cue.start).collect();
    assert_eq!(starts, [62000, 62500, 62500, 62500, 6_000_070]);
}

#[test]
fn lines_without_a_timestamp_and_section_labels_are_counted_and_text_after_a_label_is_kept() {
    let captions =
        parse_lrc("just words\n[Chorus]\n[00:01.00][Chorus] la la\n\n  \n[00:02.00]b\n").unwrap();
    assert_eq!(count(&captions, Construct::UntimedLine), 2);
    assert_eq!(captions.cues.len(), 2);
    assert_eq!(text(&captions.cues[0].spans), "[Chorus] la la");
}

#[test]
fn bidi_marks_and_right_to_left_and_chinese_text_pass_through() {
    let arabic = parse_lrc(&fixture_text("arabic.lrc")).unwrap();
    assert_eq!(text(&arabic.cues[1].spans), "\u{200F}أهلا وسهلا\u{200F}");
    assert_eq!(text(&arabic.cues[0].spans), "مرحبا بالعالم");
    let chinese = parse_lrc(&fixture_text("chinese.lrc")).unwrap();
    assert_eq!(text(&chinese.cues[0].spans), "你问我爱你有多深");
}

#[test]
fn a_malformed_timestamp_or_offset_is_refused_with_its_line() {
    for bad in [
        "[00:99.00]x",
        "[00:1x.00]x",
        "[0:00.0000]x",
        "[1:2:3]x",
        "[12]x",
    ] {
        let error = parse_lrc(&format!("[00:01.00]ok\n{bad}\n")).unwrap_err();
        assert!(
            matches!(error, CaptionError::BadTiming { line: 2, .. }),
            "{bad}: {error:?}"
        );
    }
    let error = parse_lrc("[ti:x]\n[offset:soon]\n").unwrap_err();
    assert!(
        matches!(error, CaptionError::BadOffset { line: 2, .. }),
        "{error:?}"
    );
    assert!(parse_lrc("[offset:9999999999]\n").is_err());
}

#[test]
fn a_line_over_the_length_limit_is_refused_and_one_at_it_is_read() {
    let at_limit = format!("[00:01.00]{}", "a".repeat(MAX_LRC_LINE_BYTES - 10));
    assert_eq!(parse_lrc(&at_limit).unwrap().cues.len(), 1);
    let error = parse_lrc(&format!("[00:00.00]ok\n{at_limit}a\n")).unwrap_err();
    assert_eq!(
        error,
        CaptionError::LineTooLong {
            line: 2,
            limit: MAX_LRC_LINE_BYTES
        }
    );
}

#[test]
fn an_empty_file_has_no_cues() {
    assert!(parse_lrc("").unwrap().cues.is_empty());
}

#[test]
fn a_timed_lyric_after_an_id_tag_on_its_line_is_read() {
    let captions = parse_lrc(
        "[ar:Someone][00:01.00]First line\n[ti:Song] [al:Album][00:02.00][00:04.00]Second line\n",
    )
    .unwrap();
    assert_eq!(
        timed(&captions),
        [
            (1000, 2000, "First line".to_owned()),
            (2000, 4000, "Second line".to_owned()),
            (4000, 4000 + LRC_LAST_CUE_MS, "Second line".to_owned()),
        ]
    );
    assert_eq!(
        captions.metadata,
        [("ar", "Someone"), ("ti", "Song"), ("al", "Album")]
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
    );
    assert_eq!(count(&captions, Construct::IdTag), 3);
    assert_eq!(count(&captions, Construct::UntimedLine), 0);
}

#[test]
fn text_after_an_id_tag_that_has_no_timestamp_is_counted_as_an_untimed_line() {
    for line in ["[ar:Someone]words", "[ti:Song][1999]", "[ar:A][feat]"] {
        let captions = parse_lrc(&format!("{line}\n[00:01.00]a\n")).unwrap();
        assert_eq!(captions.cues.len(), 1, "{line}");
        assert_eq!(count(&captions, Construct::IdTag), 1, "{line}");
        assert_eq!(count(&captions, Construct::UntimedLine), 1, "{line}");
    }
}

#[test]
fn a_malformed_timestamp_after_an_id_tag_is_refused_with_its_line() {
    for time in ["00:61.00", "00:01,000"] {
        let refused = parse_lrc(&format!("[00:01.00]a\n[ar:Someone][{time}]Hello\n"));
        assert!(
            matches!(refused, Err(CaptionError::BadTiming { line: 2, .. })),
            "{time}: {refused:?}"
        );
    }
}

#[test]
fn an_id_tag_whose_value_holds_brackets_is_one_id_tag() {
    let captions = parse_lrc("[ti:Song [Remix]]\n[00:01.00]a\n").unwrap();
    assert_eq!(count(&captions, Construct::IdTag), 1);
    assert_eq!(count(&captions, Construct::UntimedLine), 0);
}

#[test]
fn id_tags_beyond_the_line_limit_are_refused() {
    let line = "[a:]".repeat(1000) + "\n";
    assert!(parse_lrc(&line.repeat(1000)).is_ok());
    let refused = parse_lrc(&(line.repeat(1000) + "[a:]\n"));
    assert!(
        matches!(refused, Err(CaptionError::TooManyLines { .. })),
        "{refused:?}"
    );
}

#[test]
fn a_timed_lyric_after_a_long_id_tag_is_read() {
    let title = "a long title ".repeat(20);
    let captions = parse_lrc(&format!("[ti:{title}][00:01.00]Hello\n")).unwrap();
    assert_eq!(captions.cues.len(), 1);
    assert_eq!(
        captions.metadata,
        [("ti".to_owned(), title.trim().to_owned())]
    );
    assert_eq!(count(&captions, Construct::UntimedLine), 0);
}
