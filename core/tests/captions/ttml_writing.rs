use iqleb_core::subtitle::{parse_srt, parse_ttml, parse_vtt, write_ttml};

use super::support::{fixture_text, text};

#[test]
fn writes_plain_ttml_one_paragraph_per_cue() {
    let captions = parse_srt(&fixture_text("basic.srt")).unwrap();
    let written = write_ttml(&captions).unwrap();
    assert!(written.starts_with(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<tt xmlns=\"http://www.w3.org/ns/ttml\""
    ));
    assert!(written.contains("<p begin=\"00:00:01.000\" end=\"00:00:02.500\">"));
    assert!(written.contains("<span tts:fontStyle=\"italic\">"));
    assert!(written.contains("Tom &amp; Jerry say 1 &lt; 2<br/>"));
    assert_eq!(written.matches("<p ").count(), captions.cues.len());
}

#[test]
fn written_ttml_reads_back_to_the_same_cues() {
    for name in ["basic.srt", "arabic.srt", "hebrew.srt", "cjk.srt"] {
        let source = parse_srt(&fixture_text(name)).unwrap();
        let back = parse_ttml(&write_ttml(&source).unwrap()).unwrap();
        assert_eq!(back.cues, source.cues, "{name}");
    }
}

#[test]
fn nested_and_overlapping_styles_stay_well_formed() {
    let captions = parse_vtt("WEBVTT\n\n00:01.000 --> 00:02.000\n<b>a<i>b</b>c</i>\n").unwrap();
    let written = write_ttml(&captions).unwrap();
    let back = parse_ttml(&written).unwrap();
    assert_eq!(text(&back.cues[0].spans), "<b>a</b><i><b>b</b></i><i>c</i>");
}

#[test]
fn control_characters_are_left_out() {
    let mut captions = parse_srt("1\n00:00:01,000 --> 00:00:02,000\nab\n").unwrap();
    captions.cues[0].spans = vec![iqleb_core::subtitle::Span::Text("a\u{1}b\u{b}c".to_owned())];
    let back = parse_ttml(&write_ttml(&captions).unwrap()).unwrap();
    assert_eq!(text(&back.cues[0].spans), "abc");
}

#[test]
fn spaces_and_tabs_that_default_whitespace_would_collapse_survive() {
    let source = parse_srt(concat!(
        "1\n00:00:01,000 --> 00:00:02,000\n-  Yes.\n  [door slams]\tNo.\n\n",
        "2\n00:00:03,000 --> 00:00:04,000\ntrail \n<i>lead </i> after\n\n",
        "3\n00:00:05,000 --> 00:00:06,000\none\ttab\n\n",
        "4\n00:00:07,000 --> 00:00:08,000\n lead\n\n",
        "5\n00:00:09,000 --> 00:00:10,000\nplain words <b>here</b>\n"
    ))
    .unwrap();
    let written = write_ttml(&source).unwrap();
    assert_eq!(written.matches(" xml:space=\"preserve\">").count(), 4);
    assert!(written.contains("<p begin=\"00:00:09.000\" end=\"00:00:10.000\">plain words "));
    assert_eq!(parse_ttml(&written).unwrap().cues, source.cues);
}

#[test]
fn each_kind_of_spacing_alone_marks_its_cue_and_survives() {
    for (given, read_back) in [
        ("end ", "end "),
        ("two  spaces", "two  spaces"),
        ("return\rhere", "return\rhere"),
        ("a \u{1} b", "a  b"),
    ] {
        let mut captions = parse_srt("1\n00:00:01,000 --> 00:00:02,000\nab\n").unwrap();
        captions.cues[0].spans = vec![iqleb_core::subtitle::Span::Text(given.to_owned())];
        let written = write_ttml(&captions).unwrap();
        assert!(written.contains(" xml:space=\"preserve\">"), "{given:?}");
        let back = parse_ttml(&written).unwrap();
        assert_eq!(text(&back.cues[0].spans), read_back, "{given:?}");
    }
}
