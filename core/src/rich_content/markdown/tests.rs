use super::{is_commonmark_punctuation, peel_boundary_punctuation};

#[test]
fn punctuation_covers_ascii_symbols_and_cjk_and_fullwidth_forms() {
    for character in "!#*()-:;<>@[]_{}~$+=^`|—“”…。、：（）「」【】＄＋￥€©→".chars()
    {
        assert!(is_commonmark_punctuation(character), "{character}");
    }
    for character in "aZ5 \tあ注字한é１".chars() {
        assert!(!is_commonmark_punctuation(character), "{character}");
    }
}

#[test]
fn peel_moves_punctuation_only_when_the_blocks_flanking() {
    let cases = [
        ("注意：", Some('x'), Some('こ'), ("", "注意", "：")),
        ("（含税）", Some('格'), Some('为'), ("（", "含税", "）")),
        ("C#", None, Some('c'), ("", "C", "#")),
        ("(below)", Some('e'), None, ("(", "below)", "")),
        ("Note:", None, Some(' '), ("", "Note:", "")),
        ("Note:", None, Some('('), ("", "Note:", "")),
        ("(net)", Some(' '), Some(' '), ("", "(net)", "")),
        ("(net)", Some(')'), Some('.'), ("", "(net)", "")),
        ("：", Some('注'), Some('本'), ("：", "", "")),
        ("!!", Some('a'), Some('b'), ("!", "", "!")),
        ("!!!", Some('a'), Some('b'), ("!", "!", "!")),
        ("Revenue (", Some(' '), Some('U'), ("", "Revenue", " (")),
        ("$ 5 total", Some('t'), Some(' '), ("$ ", "5 total", "")),
        ("( )", Some('a'), Some('b'), ("( ", "", ")")),
        ("plain", Some('a'), Some('b'), ("", "plain", "")),
        ("", Some('a'), Some('b'), ("", "", "")),
    ];
    for (core, before, after, expected) in cases {
        assert_eq!(
            peel_boundary_punctuation(core, before, after),
            expected,
            "{core:?} {before:?} {after:?}"
        );
    }
}
