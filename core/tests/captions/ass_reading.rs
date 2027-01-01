use iqleb_core::subtitle::{
    caption_notes, parse_ass, write_srt, write_vtt, Construct, Span, Style,
};

use super::support::{count, fixture_text, text, timed};

#[test]
fn an_aegisub_script_reads_cue_times_and_text() {
    let captions = parse_ass(&fixture_text("aegisub.ass")).unwrap();
    assert_eq!(
        timed(&captions),
        [
            (1000, 3500, "Hello, <i>world</i>!\nSecond line".to_owned()),
            (
                4000,
                6250,
                "<b>Bold</b> and <u>underlined</u> text".to_owned()
            ),
            (7000, 9000, "EXIT".to_owned()),
            (10000, 13000, "karaoke".to_owned()),
            (14000, 15000, "Fading in and out".to_owned()),
            (18000, 20000, "AnimatedReset<i>\nSoft break</i>".to_owned()),
            (21000, 22000, "Hello, commas, in the text".to_owned()),
        ]
    );
}

#[test]
fn every_construct_without_a_counterpart_is_counted() {
    let captions = parse_ass(&fixture_text("aegisub.ass")).unwrap();
    let expected = [
        (Construct::Italic, 2),
        (Construct::Bold, 1),
        (Construct::Underline, 1),
        (Construct::PositionTag, 3),
        (Construct::Comment, 1),
        (Construct::InlineComment, 1),
        (Construct::ScriptInfo, 6),
        (Construct::StyleDefinition, 3),
        (Construct::StyleName, 3),
        (Construct::Layer, 1),
        (Construct::Colour, 1),
        (Construct::FontOverride, 4),
        (Construct::Karaoke, 4),
        (Construct::Drawing, 1),
        (Construct::Fade, 3),
        (Construct::TextlessEvent, 1),
        (Construct::EmbeddedSection, 1),
    ];
    assert_eq!(captions.constructs(), expected);
}

#[test]
fn srt_and_webvtt_reports_list_the_same_counts_except_comments() {
    let captions = parse_ass(&fixture_text("aegisub.ass")).unwrap();
    let srt = caption_notes(&captions, "SRT");
    let vtt = caption_notes(&captions, "WebVTT");
    let keys = |notes: &[iqleb_core::Note]| -> Vec<String> {
        notes
            .iter()
            .map(|note| note.detail.key.clone().unwrap())
            .collect()
    };
    assert_eq!(keys(&srt).len(), 14);
    assert!(keys(&srt).contains(&"comment".to_owned()));
    assert!(!keys(&vtt).contains(&"comment".to_owned()));
    assert_eq!(keys(&srt).len(), keys(&vtt).len() + 1);
    assert!(srt.iter().all(|note| note.detail.kind.is_loss()));
}

#[test]
fn comment_events_become_webvtt_notes_and_are_dropped_from_srt() {
    let captions = parse_ass(&fixture_text("aegisub.ass")).unwrap();
    assert!(write_vtt(&captions)
        .unwrap()
        .starts_with("WEBVTT\n\nNOTE Timed by the second pass\n\n00:00:01.000"));
    assert!(!write_srt(&captions).unwrap().contains("Timed by"));
}

#[test]
fn a_legacy_ssa_script_reads_with_its_marked_field() {
    let captions = parse_ass(&fixture_text("legacy.ssa")).unwrap();
    assert_eq!(captions.cues.len(), 2);
    assert_eq!(text(&captions.cues[0].spans), "<i>Old</i> format\nline two");
    assert_eq!(captions.cues[1].start, 3000);
    assert_eq!(count(&captions, Construct::PositionTag), 1);
    assert_eq!(count(&captions, Construct::Layer), 0);
}

#[test]
fn centisecond_times_are_exact_and_short_fractions_are_read_as_fractions() {
    let captions = parse_ass(concat!(
        "[Events]\nFormat: Start, End, Text\n",
        "Dialogue: 1:02:03.45,1:02:03.5,a\n",
    ))
    .unwrap();
    assert_eq!(captions.cues[0].start, 3_723_450);
    assert_eq!(captions.cues[0].end, 3_723_500);
}

#[test]
fn escapes_open_styles_and_bidi_marks_inside_blocks_are_handled() {
    let captions = parse_ass(concat!(
        "[Events]\nFormat: Start, End, Text\n",
        "Dialogue: 0:00:01.00,0:00:02.00,\\{x\\} a\\hb {\\i1\u{200F}}open\n",
    ))
    .unwrap();
    assert_eq!(
        captions.cues[0].spans,
        [
            Span::Text("{x} a\u{A0}b ".to_owned()),
            Span::Open(Style::Italic),
            Span::Text("\u{200F}open".to_owned()),
            Span::Close(Style::Italic),
        ]
    );
}

#[test]
fn arabic_and_hebrew_text_with_bidi_marks_survives_to_srt() {
    let captions = parse_ass(&fixture_text("arabic.ass")).unwrap();
    let srt = write_srt(&captions).unwrap();
    assert!(srt.contains("\u{200F}<i>\u{200F}مرحبا بالعالم</i>\u{200F}"));
    assert!(srt.contains("\u{202B}שלום עולם\u{202C}\nمرحبا"));
}
