use iqleb_core::subtitle::{parse_ass, plain_text_notes, write_plain_text, Construct};

use super::support::{count, fixture_text};

fn flatten(name: &str) -> String {
    write_plain_text(&parse_ass(&fixture_text(name)).unwrap())
}

#[test]
fn an_aegisub_script_keeps_only_dialogue_text_and_line_breaks() {
    assert_eq!(
        flatten("aegisub.ass"),
        "Hello, world!\nSecond line\n\nBold and underlined text\n\nEXIT\n\nkaraoke\n\nFading in and out\n\nAnimatedReset\nSoft break\n\nHello, commas, in the text\n"
    );
}

#[test]
fn a_legacy_ssa_script_flattens_to_the_same_rules() {
    assert_eq!(flatten("legacy.ssa"), "Old format\nline two\n\nTop\n");
}

#[test]
fn right_to_left_text_and_bidi_marks_pass_through() {
    assert_eq!(
        flatten("arabic.ass"),
        "\u{200f}\u{200f}مرحبا بالعالم\u{200f}\n\n\u{202b}שלום עולם\u{202c}\nمرحبا\n"
    );
}

#[test]
fn comment_events_and_inline_comments_are_counted_not_written() {
    let captions = parse_ass(&fixture_text("aegisub.ass")).unwrap();
    assert_eq!(count(&captions, Construct::Comment), 1);
    let notes = plain_text_notes(&captions, false);
    assert_eq!(notes.len(), captions.constructs().len());
    assert!(!write_plain_text(&captions).contains("Timed by the second pass"));
    assert!(!write_plain_text(&captions).contains("this is a note"));
}

#[test]
fn a_script_without_dialogue_writes_empty_text_with_a_note() {
    let captions = parse_ass(
        "[Script Info]\nScriptType: v4.00+\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nComment: 0,0:00:00.00,0:00:01.00,Default,,0,0,0,,only a comment\n",
    )
    .unwrap();
    let text = write_plain_text(&captions);
    assert_eq!(text, "");
    let notes = plain_text_notes(&captions, text.is_empty());
    assert_eq!(notes.last().unwrap().detail.kind.code(), "captionTextEmpty");
}
