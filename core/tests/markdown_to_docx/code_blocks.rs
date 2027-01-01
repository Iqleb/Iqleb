use super::support::*;

#[test]
fn code_blocks_end_without_a_trailing_line_break_in_docx() {
    for (name, markdown, expected) in [
        ("code_one", "```\none\n```\n\nafter\n", ["one", "after"]),
        (
            "code_many",
            "```\nfirst\nsecond\n```\n\nafter\n",
            ["first\nsecond", "after"],
        ),
        (
            "code_blank_tail",
            "```\nfirst\n\n```\n\nafter\n",
            ["first\n", "after"],
        ),
        (
            "code_indented",
            "para\n\n    ind1\n    ind2\n\nafter\n",
            ["ind1\nind2", "after"],
        ),
        (
            "code_crlf",
            "```\r\nfirst\r\nsecond\r\n```\r\n\r\nafter\r\n",
            ["first\nsecond", "after"],
        ),
    ] {
        let document = markdown_to_docx_document(name, markdown);
        let texts: Vec<String> = document.sections[0]
            .blocks
            .iter()
            .map(paragraph_text)
            .collect();
        let tail = &texts[texts.len() - 2..];
        assert_eq!(tail, expected, "{name}");
    }
}

#[test]
fn code_blocks_in_lists_and_quotes_and_at_the_end_have_no_trailing_line_break() {
    for (name, markdown, expected) in [
        (
            "code_end",
            "before\n\n```\nlast\nblock\n```\n",
            "last\nblock",
        ),
        (
            "code_list",
            "- item\n\n  ```\n  a\n  b\n  ```\n\n- two\n",
            "a\nb",
        ),
        ("code_quote", "> quote\n>\n> ```\n> a\n> b\n> ```\n", "a\nb"),
    ] {
        let document = markdown_to_docx_document(name, markdown);
        let texts: Vec<String> = document.sections[0]
            .blocks
            .iter()
            .map(paragraph_text)
            .collect();
        assert!(
            texts.iter().any(|text| text == expected),
            "{name}: {texts:?}"
        );
        assert!(texts.iter().all(|text| !text.ends_with('\n')), "{name}");
    }
}
