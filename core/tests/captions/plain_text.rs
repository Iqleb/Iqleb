use iqleb_core::subtitle::{parse_srt, parse_vtt, plain_text_notes, write_plain_text, Construct};

use super::support::{count, fixture_text};

fn flatten_srt(name: &str) -> String {
    write_plain_text(&parse_srt(&fixture_text(name)).unwrap())
}

#[test]
fn arabic_text_and_bidi_marks_are_written_as_read() {
    assert_eq!(
        flatten_srt("arabic.srt"),
        "مرحبا بالعالم\n\n\u{200F}العدد 42 في النص\u{200F}\n\nكيف حالك؟\n"
    );
}

#[test]
fn hebrew_text_and_bidi_marks_are_written_as_read() {
    assert_eq!(
        flatten_srt("hebrew.srt"),
        "שלום עולם\n\n\u{200F}גרסה 2.0 זמינה\u{200E}\n"
    );
}

#[test]
fn cjk_text_is_written_without_tags_or_position_overrides() {
    assert_eq!(
        flatten_srt("cjk.srt"),
        "你好，世界\n\nこんにちは\n안녕하세요\n"
    );
}

#[test]
fn multi_line_cues_keep_their_line_breaks_and_unescaped_characters() {
    assert_eq!(
        flatten_srt("basic.srt"),
        "Hello, world.\n\nTom & Jerry say 1 < 2\nand bold under\n\n- Two lines\n- of dialogue\n"
    );
}

#[test]
fn a_markup_heavy_webvtt_file_keeps_only_the_spoken_text() {
    let captions = parse_vtt(&fixture_text("features.vtt")).unwrap();
    assert_eq!(
        write_plain_text(&captions),
        "Hello & welcome\n\nShout quiet مرحبا\n\n漢kan word later \u{200E}x\u{200F}\n"
    );
}

#[test]
fn every_removed_construct_is_counted_including_carried_styles() {
    let captions = parse_vtt(&fixture_text("features.vtt")).unwrap();
    let notes = plain_text_notes(&captions, false);
    assert_eq!(notes.len(), captions.constructs().len());
    assert_eq!(count(&captions, Construct::VoiceSpan), 1);
    let italic = notes
        .iter()
        .find(|note| note.detail.key.as_deref() == Some("italic"))
        .unwrap();
    assert!(italic
        .text
        .starts_with("Plain text has no counterpart for italic"));
    assert_eq!(italic.detail.count, Some(1));
}

#[test]
fn timing_is_removed_without_a_timing_note() {
    let captions =
        parse_srt("1\n00:00:05,000 --> 00:00:01,000\na\n\n2\n00:00:02,000 --> 00:00:03,000\nb\n")
            .unwrap();
    assert!(!captions.timing_issues().is_empty());
    assert!(plain_text_notes(&captions, false).is_empty());
    assert_eq!(write_plain_text(&captions), "a\n\nb\n");
}

#[test]
fn cues_are_not_deduplicated_merged_or_reordered() {
    let captions = parse_srt(
        "1\n00:00:05,000 --> 00:00:06,000\nsame\n\n2\n00:00:01,000 --> 00:00:02,000\nsame\n",
    )
    .unwrap();
    assert_eq!(write_plain_text(&captions), "same\n\nsame\n");
}

#[test]
fn cues_with_no_text_leave_no_blank_run() {
    let captions = parse_srt(
        "1\n00:00:01,000 --> 00:00:02,000\na\n\n2\n00:00:02,000 --> 00:00:03,000\n<i></i>\n\n3\n00:00:03,000 --> 00:00:04,000\nb\n",
    )
    .unwrap();
    assert_eq!(write_plain_text(&captions), "a\n\nb\n");
}

#[test]
fn empty_captions_write_empty_text_with_a_note() {
    for captions in [
        parse_srt("").unwrap(),
        parse_vtt(&fixture_text("header-only.vtt")).unwrap(),
    ] {
        let text = write_plain_text(&captions);
        assert_eq!(text, "");
        let notes = plain_text_notes(&captions, text.is_empty());
        assert_eq!(notes.last().unwrap().detail.kind.code(), "captionTextEmpty");
    }
}
