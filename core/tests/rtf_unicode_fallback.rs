use crate::rtf_support::{paragraphs, text};

fn lines(body: &str) -> Vec<String> {
    let rtf = format!(r"{{\rtf1\ansi\ansicpg1252\deff0{{\fonttbl{{\f0 Arial;}}}}{body}\par}}");
    let read = iqleb_core::rich_content::read_rtf_bytes(rtf.as_bytes()).expect("the text reads");
    paragraphs(&read.document).into_iter().map(text).collect()
}

#[test]
fn a_character_word_or_symbol_is_the_whole_fallback() {
    for (body, expected) in [
        (r"\uc1 Take 5\u8211\endash 10 days", "Take 5–10 days"),
        (r"\uc1 a\u8212\emdash 10", "a—10"),
        (r"\uc1 it\u8217\rquote 1s", "it’1s"),
        (r"\uc1 a\u8209\_10", "a\u{2011}10"),
        (r"\uc1 a\u160\~10", "a\u{a0}10"),
        (r"\uc2 a\u8211\endash\endash 10", "a–10"),
        (r"\uc2 a\u8211\'96\endash 10", "a–10"),
        (r"\uc1 a\u8211\bin2 xx10", "a–10"),
        (r"\uc1 a\u-10179\endash\u-8704\endash 10", "a\u{1f600}10"),
    ] {
        assert_eq!(lines(body), [expected], "{body}");
    }
}

#[test]
fn a_formatting_word_in_the_fallback_still_applies_and_keeps_the_text_after_it() {
    assert_eq!(lines(r"\uc1 a\u8211\par 10"), ["a–", "10"]);
    assert_eq!(lines(r"\uc1\u8226\tab 10"), ["•\t10"]);
}

#[test]
fn byte_and_hex_fallbacks_and_characters_without_one_still_read() {
    for (body, expected) in [
        (r"\uc1 a\u8211\'96 10", "a– 10"),
        (r"\uc1 a\u8211-10", "a–10"),
        (r"\uc2 a\u8211\'96\'9610", "a–10"),
        (r"\uc0 a\u8211\endash 10", "a––10"),
        (r"\uc1 a\u8211\u8212?10", "a–—10"),
        (r"\uc1 {a\u8211}\endash 10", "a––10"),
        (r"\uc1 a\u8211{x}10", "a–x10"),
    ] {
        assert_eq!(lines(body), [expected], "{body}");
    }
}

#[test]
fn a_word_fallback_in_the_title_and_a_link_target_is_left_out() {
    let rtf = r#"{\rtf1\ansi{\info{\title 5\u8211\endash 10}}{\field{\*\fldinst HYPERLINK "https://example.com/5\u8211\endash 10"}{\fldrslt x}}\par}"#;
    let read = iqleb_core::rich_content::read_rtf_bytes(rtf.as_bytes()).expect("the file reads");
    assert_eq!(read.document.metadata.title.as_deref(), Some("5–10"));
    let link = paragraphs(&read.document)[0].runs[0].link.clone();
    assert_eq!(link.unwrap().target, "https://example.com/5–10");
}
