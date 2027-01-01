use iqleb_core::subtitle::{parse_vtt, CaptionError, Construct};

use super::support::{count, fixture_text, text};

#[test]
fn the_first_line_must_be_the_webvtt_signature() {
    assert_eq!(
        parse_vtt("WEBVTTX\n\n00:01.000 --> 00:02.000\nA\n").unwrap_err(),
        CaptionError::NotWebVtt
    );
    assert_eq!(
        parse_vtt("1\n00:00:01,000 --> 00:00:02,000\nA\n").unwrap_err(),
        CaptionError::NotWebVtt
    );
    assert!(parse_vtt("WEBVTT\n").unwrap().cues.is_empty());
    assert!(parse_vtt("WEBVTT\tcomment\n").unwrap().cues.is_empty());
}

#[test]
fn reads_optional_hours_ids_and_settings() {
    let captions = parse_vtt(
        "WEBVTT\n\nfirst\n00:01.250 --> 00:02.000 align:start\nA\n\n123:00:00.000 --> 123:00:01.000\nB\n",
    )
    .unwrap();
    assert_eq!(captions.cues[0].start, 1_250);
    assert_eq!(captions.cues[1].start, 123 * 3_600_000);
    assert_eq!(count(&captions, Construct::CueId), 1);
    assert_eq!(count(&captions, Construct::CueSettings), 1);
}

#[test]
fn counts_every_construct_of_the_feature_sampler_and_keeps_cue_text() {
    let captions = parse_vtt(&fixture_text("features.vtt")).unwrap();
    let expected = [
        (Construct::Italic, 1),
        (Construct::HeaderText, 2),
        (Construct::CueId, 1),
        (Construct::CueSettings, 1),
        (Construct::NoteBlock, 1),
        (Construct::StyleBlock, 1),
        (Construct::RegionBlock, 1),
        (Construct::ClassSpan, 1),
        (Construct::VoiceSpan, 1),
        (Construct::LanguageSpan, 1),
        (Construct::Ruby, 1),
        (Construct::TimestampTag, 1),
        (Construct::StyleClass, 1),
    ];
    assert_eq!(captions.constructs(), expected);
    let texts: Vec<String> = captions.cues.iter().map(|cue| text(&cue.spans)).collect();
    assert_eq!(
        texts,
        [
            "Hello & welcome",
            "Shout <i>quiet</i> مرحبا",
            "漢kan word later \u{200E}x\u{200F}",
        ]
    );
}

#[test]
fn a_block_without_timing_is_counted_and_a_bad_timestamp_is_refused() {
    let captions = parse_vtt("WEBVTT\n\njust text\n\n00:01.000 --> 00:02.000\nA\n").unwrap();
    assert_eq!(count(&captions, Construct::UntimedBlock), 1);
    assert_eq!(captions.cues.len(), 1);
    let error = parse_vtt("WEBVTT\n\n00:01,000 --> 00:02.000\nA\n").unwrap_err();
    assert!(
        matches!(error, CaptionError::BadTiming { line: 3, .. }),
        "{error:?}"
    );
}

#[test]
fn unknown_tags_are_counted_and_unknown_entities_kept_literally() {
    let captions =
        parse_vtt("WEBVTT\n\n00:01.000 --> 00:02.000\n<span>a</span> &copy; &#x41;&#66;\n")
            .unwrap();
    assert_eq!(count(&captions, Construct::UnknownTag), 1);
    assert_eq!(text(&captions.cues[0].spans), "a &copy; AB");
}

#[test]
fn only_ascii_whitespace_pads_a_webvtt_timing_line() {
    for padding in ["\u{0B}", "\u{A0}", "\u{85}", "\u{2003}", "\u{3000}"] {
        let vtt = format!(
            "WEBVTT\n\n{padding}00:00:00.000{padding}-->{padding}00:00:01.000{padding}\ntext\n"
        );
        let error = parse_vtt(&vtt).unwrap_err();
        assert!(
            matches!(error, CaptionError::BadTiming { line: 3, .. }),
            "{padding:?}: {error:?}"
        );
    }
    let padded = "WEBVTT\n\n \t\u{0C}00:00:00.000 \t\u{0C}-->\t\u{0C} 00:00:01.000\u{0C}\ntext\n";
    assert_eq!(parse_vtt(padded).unwrap().cues.len(), 1);
}

#[test]
fn a_less_than_sign_that_starts_no_tag_is_text() {
    for (cue, expected, unknown) in [
        ("5 < 6 is true", "5 < 6 is true", 0),
        ("a <b", "a <b", 0),
        ("x <", "x <", 0),
        ("a < b > c", "a < b > c", 0),
        ("I <3 you <i>so</i>", "I <3 you <i>so</i>", 0),
        ("<<i>a</i>", "<<i>a</i>", 0),
        ("a <\nb> c", "a <\nb> c", 0),
        ("a <x> b", "a  b", 1),
        ("a <> b", "a  b", 1),
    ] {
        let captions = parse_vtt(&format!("WEBVTT\n\n00:01.000 --> 00:02.000\n{cue}\n")).unwrap();
        assert_eq!(text(&captions.cues[0].spans), expected, "{cue}");
        assert_eq!(count(&captions, Construct::UnknownTag), unknown, "{cue}");
    }
}

#[test]
fn a_cue_of_many_less_than_signs_is_kept() {
    let cue = "<".repeat(1_000_000);
    let captions = parse_vtt(&format!("WEBVTT\n\n00:01.000 --> 00:02.000\n{cue}\n")).unwrap();
    assert!(text(&captions.cues[0].spans) == cue);
}
