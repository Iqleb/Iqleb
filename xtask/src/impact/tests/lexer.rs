use super::tokens::{tokens, TokenKind, TokenKind::*};

fn lexed(text: &str) -> Vec<(TokenKind, &str)> {
    tokens(text).iter().map(|t| (t.kind, t.text)).collect()
}

#[test]
fn each_token_form_is_one_token() {
    let cases = [
        ("r\"a\\\"", Text),
        ("r#\"a \" b\"#", Text),
        ("br##\"a\"# b\"##", Text),
        ("cr\"a\"", Text),
        ("\"a \\\" b // c\"", Text),
        ("b\"a\\\\\"", Text),
        ("c\"a\"", Text),
        ("'a'", Text),
        ("'\\''", Text),
        ("'\\u{1F600}'", Text),
        ("'\u{e9}'", Text),
        ("b'\\''", Text),
        ("b'\"'", Text),
        ("'a", Lifetime),
        ("'static", Lifetime),
        ("'_", Lifetime),
        ("r#type", Word),
        ("\u{e9}t\u{e9}", Word),
        ("0x1f_u8", Word),
        ("/// a", Doc),
        ("//! a", Doc),
        ("/** a */", Doc),
        ("/*! a /* b */ c */", Doc),
        ("{", Mark),
    ];
    for (text, kind) in cases {
        assert_eq!(lexed(text), [(kind, text)], "{text}");
    }
}

#[test]
fn ordinary_comments_are_dropped() {
    for comment in ["// a", "//// a", "/* a /* b */ c */", "/**/", "/*** a */"] {
        let text = format!("x{comment}\ny");
        assert_eq!(lexed(&text), [(Word, "x"), (Word, "y")], "{comment}");
    }
}

#[test]
fn lifetimes_do_not_start_a_character() {
    assert_eq!(
        lexed("<'a>('b')"),
        [
            (Mark, "<"),
            (Lifetime, "'a"),
            (Mark, ">"),
            (Mark, "("),
            (Text, "'b'"),
            (Mark, ")"),
        ]
    );
}

#[test]
fn lines_count_the_newlines_inside_tokens_and_comments() {
    let found = tokens("\"a\nb\" /* c\n */ d\ne");
    let lines: Vec<u32> = found.iter().map(|token| token.line).collect();
    assert_eq!(lines, [1, 3, 4]);
}

#[test]
fn unfinished_tokens_end_at_the_end_of_the_text() {
    for text in [
        "", "\"", "\"\\", "'", "'\\", "b'", "b\"", "r#\"a\"", "r#", "/*", "/* /* */", "/", "b",
        "\u{e9}'",
    ] {
        let length: usize = tokens(text).iter().map(|token| token.text.len()).sum();
        assert!(length <= text.len(), "{text}");
    }
}
