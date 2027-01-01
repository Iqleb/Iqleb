use iqleb_core::subtitle::{
    parse_srt, parse_vtt, write_srt, write_vtt, CaptionError, Construct, TimingIssue,
};

use super::support::{count, text};

fn srt_with(timing: &str) -> String {
    format!("1\n{timing}\ntext\n")
}

fn vtt_with(timing: &str) -> String {
    format!("WEBVTT\n\n{timing}\ntext\n")
}

#[test]
fn malformed_srt_timing_lines_are_refused_with_the_cue_line() {
    let hostile = [
        "00:00:01,000 -> 00:00:02,000",
        "00:00:01,000 -- 00:00:02,000",
        "00:00:01,000 \u{2192} 00:00:02,000",
        "00:00:01,00 --> 00:00:02,000",
        "00:00:01,0000 --> 00:00:02,000",
        "00:00:61,000 --> 00:00:62,000",
        "00:60:01,000 --> 00:61:02,000",
        "-00:00:01,000 --> 00:00:02,000",
        "+0:00:01,000 --> 00:00:02,000",
        "00:00:01;000 --> 00:00:02;000",
        "00:00:01 --> 00:00:02",
        "1:2:3,4 --> 5:6:7,8",
        "000:00:01,000 --> 000:00:02,000",
        "\u{FF10}\u{FF10}:00:01,000 --> 00:00:02,000",
        "00:00:01,000 -->",
        "--> 00:00:02,000",
        "-->",
        "00:00:01,000 --> 00:00:02,000:00",
        "00:00:01\x000 --> 00:00:02,000",
        "00:00:01,000 --> \u{200F}00:00:02,000",
    ];
    for timing in hostile {
        let error = parse_srt(&srt_with(timing)).unwrap_err();
        assert!(
            matches!(
                error,
                CaptionError::BadTiming { line: 2, .. } | CaptionError::MissingTiming { .. }
            ),
            "{timing:?}: {error:?}"
        );
        assert!(error.to_string().contains("line"), "{timing:?}: {error}");
    }
}

#[test]
fn malformed_webvtt_timing_lines_are_refused_with_the_cue_line() {
    let hostile = [
        "00:00:01,000 --> 00:00:02,000",
        "00:01.00 --> 00:02.000",
        "00:61.000 --> 00:62.000",
        "1:01.000 --> 1:02.000",
        "0:00:01.000 --> 0:00:02.000",
        "00:00:00:01.000 --> 00:00:00:02.000",
        "01.000 --> 02.000",
        "00:00:01.000 -->",
        "--> 00:00:02.000",
        "1234567890:00:01.000 --> 1234567890:00:02.000",
        "00:00:01.000 --> 00:00:02.000x",
    ];
    for timing in hostile {
        let error = parse_vtt(&vtt_with(timing)).unwrap_err();
        assert!(
            matches!(error, CaptionError::BadTiming { line: 3, .. }),
            "{timing:?}: {error:?}"
        );
    }
}

#[test]
fn a_webvtt_block_whose_arrow_is_missing_is_an_untimed_block_not_a_cue() {
    for timing in ["00:00:01.000 00:00:02.000", "00:00:01.000 -> 00:00:02.000"] {
        let captions = parse_vtt(&vtt_with(timing)).unwrap();
        assert!(captions.cues.is_empty(), "{timing:?}");
        assert_eq!(count(&captions, Construct::UntimedBlock), 1, "{timing:?}");
    }
}

#[test]
fn reversed_and_negative_ranges_are_kept_exactly() {
    let srt = "1\n00:00:05,000 --> 00:00:01,000\nback\n\n2\n00:00:00,000 --> 00:00:00,000\nzero\n";
    let captions = parse_srt(srt).unwrap();
    assert_eq!(captions.cues[0].start, 5_000);
    assert_eq!(captions.cues[0].end, 1_000);
    assert_eq!(
        captions.timing_issues(),
        [
            (TimingIssue::ZeroDuration, 1),
            (TimingIssue::NegativeDuration, 1),
            (TimingIssue::OutOfOrder, 1),
        ]
    );
    assert_eq!(
        write_srt(&parse_vtt(&write_vtt(&captions).unwrap()).unwrap()).unwrap(),
        srt
    );
}

#[test]
fn hour_fields_are_bounded_by_the_format_and_never_overflow() {
    assert!(parse_srt(&srt_with("100:00:00,000 --> 100:00:01,000")).is_err());
    let widest = "999999999:59:59.999";
    let captions = parse_vtt(&vtt_with(&format!("{widest} --> {widest}"))).unwrap();
    assert_eq!(captions.cues[0].start, 3_599_999_999_999_999);
    assert!(write_vtt(&captions)
        .unwrap()
        .contains(&format!("{widest} --> {widest}")));
    assert_eq!(
        write_srt(&captions).unwrap_err(),
        CaptionError::BeyondSrtRange {
            cue: 1,
            at: widest.into()
        }
    );
    assert!(parse_vtt(&vtt_with("1000000000:00:00.000 --> 1000000000:00:01.000")).is_err());
    let mut past = captions;
    past.cues[0].end += 1;
    assert_eq!(
        write_vtt(&past).unwrap_err(),
        CaptionError::BeyondVttRange {
            cue: 1,
            at: "1000000000:00:00.000".into()
        }
    );
}

#[test]
fn nul_bytes_stay_in_cue_text_and_break_headers_and_timings() {
    let srt = parse_srt("1\n00:00:01,000 --> 00:00:02,000\na\0b\n").unwrap();
    assert_eq!(text(&srt.cues[0].spans), "a\0b");
    let vtt = write_vtt(&srt).unwrap();
    assert_eq!(
        write_srt(&parse_vtt(&vtt).unwrap()).unwrap(),
        write_srt(&srt).unwrap()
    );
    assert_eq!(
        parse_vtt("WEBVTT\0\n\n").unwrap_err(),
        CaptionError::NotWebVtt
    );
    assert!(parse_srt("1\n00:00:01,000 --> 00:00:02,000\0\na\n").is_err());
    assert!(parse_srt("\0\0\0\0").is_err());
    assert!(parse_vtt("\0WEBVTT\n").is_err());
}

#[test]
fn every_line_ending_style_reads_the_same_cues() {
    let cues = [
        "1",
        "00:00:01,000 --> 00:00:02,000",
        "A",
        "",
        "2",
        "00:00:03,000 --> 00:00:04,000",
        "B",
        "",
    ];
    let reference = parse_srt(&cues.join("\n")).unwrap();
    for ending in ["\r\n", "\r"] {
        assert_eq!(
            parse_srt(&cues.join(ending)).unwrap(),
            reference,
            "{ending:?}"
        );
    }
    let mixed =
        "1\r00:00:01,000 --> 00:00:02,000\nA\r\n\n2\n00:00:03,000 --> 00:00:04,000\r\nB\r\r";
    assert_eq!(parse_srt(mixed).unwrap(), reference);
    let separator =
        "1\n00:00:01,000 --> 00:00:02,000\nA\n \t \n2\n00:00:03,000 --> 00:00:04,000\nB\n";
    assert_eq!(parse_srt(separator).unwrap(), reference);
}

#[test]
fn unicode_line_separators_are_text_not_cue_boundaries() {
    let source = "1\n00:00:01,000 --> 00:00:02,000\nA\u{2028}B\u{85}C\u{0B}D\u{0C}E\n";
    let captions = parse_srt(source).unwrap();
    assert_eq!(captions.cues.len(), 1);
    assert_eq!(
        text(&captions.cues[0].spans),
        "A\u{2028}B\u{85}C\u{0B}D\u{0C}E"
    );
}

#[test]
fn a_byte_order_mark_inside_the_text_is_kept_and_one_leading_the_text_is_not_a_cue_number() {
    let inside = "1\n00:00:01,000 --> 00:00:02,000\na\u{FEFF}b\n\n\u{FEFF}2\n00:00:03,000 --> 00:00:04,000\nc\n";
    let error = parse_srt(inside).unwrap_err();
    assert_eq!(error, CaptionError::MissingTiming { line: 5 });
    let kept = parse_srt("1\n00:00:01,000 --> 00:00:02,000\na\u{FEFF}b\n").unwrap();
    assert_eq!(text(&kept.cues[0].spans), "a\u{FEFF}b");
    let vtt = parse_vtt("WEBVTT\n\n00:00:01.000 --> 00:00:02.000\n\u{FEFF}a\n").unwrap();
    assert_eq!(text(&vtt.cues[0].spans), "\u{FEFF}a");
}

#[test]
fn an_override_block_is_a_position_tag_up_to_512_bytes_and_text_beyond() {
    let block = |inner: usize| format!("{{\\an8{}}}", "x".repeat(inner));
    let cue = |tag: &str| format!("1\n00:00:01,000 --> 00:00:02,000\n{tag}kept\n");
    let at_limit = parse_srt(&cue(&block(512 - 6))).unwrap();
    assert_eq!(count(&at_limit, Construct::PositionTag), 1);
    assert_eq!(text(&at_limit.cues[0].spans), "kept");
    let over = block(512 - 6 + 1);
    let past_limit = parse_srt(&cue(&over)).unwrap();
    assert_eq!(count(&past_limit, Construct::PositionTag), 0);
    assert_eq!(text(&past_limit.cues[0].spans), format!("{over}kept"));
    let many = parse_srt(&cue(&"{\\an8}".repeat(4096))).unwrap();
    assert_eq!(count(&many, Construct::PositionTag), 4096);
}

#[test]
fn unclosed_markup_is_text_in_both_formats() {
    let srt = parse_srt("1\n00:00:01,000 --> 00:00:02,000\n<<{{ <i <font </ {\\an8\n").unwrap();
    assert_eq!(text(&srt.cues[0].spans), "<<{{ <i <font </ {\\an8");
    let vtt = parse_vtt("WEBVTT\n\n00:00:01.000 --> 00:00:02.000\n&&&& <v <c. </ <00:\n").unwrap();
    assert_eq!(text(&vtt.cues[0].spans), "&&&& <v <c. </ <00:");
}
