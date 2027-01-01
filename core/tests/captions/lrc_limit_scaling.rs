use iqleb_core::subtitle::{
    parse_lrc, CaptionError, MAX_CUES, MAX_LRC_CUE_TEXT_BYTES, MAX_LRC_LINES, MAX_LRC_LINE_BYTES,
};

fn lines(count: usize) -> String {
    vec!["x"; count].join("\n")
}

fn line_of(size: usize) -> String {
    format!("[00:01.00]{}", "a".repeat(size - 10))
}

fn stamped(count: usize) -> String {
    format!("{}x\n", "[00:00.00]".repeat(count))
}

#[test]
fn lines_at_the_limit_are_read_and_beyond_it_refused_at_n_plus_one_and_eight_n() {
    assert!(parse_lrc(&lines(MAX_LRC_LINES)).unwrap().cues.is_empty());
    for text in [
        lines(MAX_LRC_LINES + 1),
        lines(8 * MAX_LRC_LINES),
        "\n".repeat(MAX_LRC_LINES),
    ] {
        assert_eq!(
            parse_lrc(&text).unwrap_err(),
            CaptionError::TooManyLines {
                limit: MAX_LRC_LINES
            },
            "{}",
            text.len()
        );
    }
}

#[test]
fn line_length_at_the_limit_is_read_and_beyond_it_refused_at_n_plus_one_and_eight_n() {
    assert_eq!(
        parse_lrc(&line_of(MAX_LRC_LINE_BYTES)).unwrap().cues.len(),
        1
    );
    for size in [MAX_LRC_LINE_BYTES + 1, 8 * MAX_LRC_LINE_BYTES] {
        assert_eq!(
            parse_lrc(&line_of(size)).unwrap_err(),
            CaptionError::LineTooLong {
                line: 1,
                limit: MAX_LRC_LINE_BYTES
            },
            "{size}"
        );
    }
}

#[test]
fn cues_at_the_limit_are_read_and_beyond_it_refused_at_n_plus_one_and_eight_n() {
    let per_line = 400;
    let at_limit = stamped(per_line).repeat(MAX_CUES / per_line);
    assert_eq!(parse_lrc(&at_limit).unwrap().cues.len(), MAX_CUES);
    assert_eq!(
        parse_lrc(&format!("{at_limit}{}", stamped(1))).unwrap_err(),
        CaptionError::TooManyCues { limit: MAX_CUES }
    );
    let eight = stamped(per_line).repeat(8 * MAX_CUES / per_line);
    assert_eq!(
        parse_lrc(&eight).unwrap_err(),
        CaptionError::TooManyCues { limit: MAX_CUES }
    );
}

#[test]
fn expanded_text_at_the_limit_is_read_and_beyond_it_refused_at_n_plus_one_and_eight_n() {
    let heavy = format!("{}{}\n", "[00:00.00]".repeat(128), "x".repeat(2048));
    let lines_at_limit = MAX_LRC_CUE_TEXT_BYTES / (128 * 2048);
    let at_limit = heavy.repeat(lines_at_limit);
    assert_eq!(
        parse_lrc(&at_limit).unwrap().cues.len(),
        lines_at_limit * 128
    );
    let too_much = CaptionError::TooMuchText {
        limit: MAX_LRC_CUE_TEXT_BYTES,
    };
    assert_eq!(
        parse_lrc(&format!("{at_limit}{}", stamped(1))).unwrap_err(),
        too_much
    );
    assert_eq!(
        parse_lrc(&heavy.repeat(8 * lines_at_limit)).unwrap_err(),
        too_much
    );
}

#[test]
fn offsets_at_the_limit_are_read_and_beyond_it_refused_at_n_plus_one_and_eight_n() {
    let limit: i64 = 59_999_999;
    for value in [limit, -limit] {
        assert!(parse_lrc(&format!("[offset:{value}]\n[00:01.00]x\n")).is_ok());
    }
    for value in [limit + 1, -(limit + 1), 8 * limit] {
        assert!(
            matches!(
                parse_lrc(&format!("[offset:{value}]\n")).unwrap_err(),
                CaptionError::BadOffset { line: 1, .. }
            ),
            "{value}"
        );
    }
}

#[test]
fn id_tag_keys_and_bracket_contents_stop_at_their_limits() {
    let key = |size: usize| format!("[{}:v]\n[00:01.00]x\n", "a".repeat(size));
    for (size, tagged) in [(16, true), (17, false), (128, false)] {
        let captions = parse_lrc(&key(size)).unwrap();
        assert_eq!(captions.metadata.len(), usize::from(tagged), "{size}");
        assert_eq!(captions.cues.len(), 1, "{size}");
    }
    let bracket = |size: usize| format!("[{}]x\n", "1".repeat(size));
    assert!(matches!(
        parse_lrc(&bracket(63)).unwrap_err(),
        CaptionError::BadTiming { line: 1, .. }
    ));
    for size in [64, 8 * 64] {
        let captions = parse_lrc(&bracket(size)).unwrap();
        assert!(captions.cues.is_empty(), "{size}");
        assert_eq!(
            captions.constructs().iter().map(|(_, n)| n).sum::<u64>(),
            1,
            "{size}"
        );
    }
}
