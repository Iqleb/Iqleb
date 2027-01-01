use super::support::*;

#[test]
fn a_directive_name_is_read_without_regard_to_case() {
    for name in ["warning", "Warning", "WARNING", "Warning "] {
        let one_line = format!("Before.\n\n.. {name}:: Do not mix\n\nAfter.\n");
        assert_eq!(
            plain(&rst(&one_line)),
            "Before.\n\nWarning:\n\nDo not mix\n\nAfter.",
            "{name:?}"
        );
        let body = format!("Before.\n\n.. {name}::\n\n   Do not mix\n\nAfter.\n");
        assert_eq!(plain(&rst(&body)), plain(&rst(&one_line)), "{name:?}");
    }
}

#[test]
fn a_capitalised_directive_is_reported_like_a_lower_case_one() {
    for (capital, small) in [
        (
            ".. Raw:: html\n\n   <b>x</b>\n",
            ".. raw:: html\n\n   <b>x</b>\n",
        ),
        (".. Unknown-One:: x\n", ".. unknown-one:: x\n"),
        (
            "|x|\n\n.. |x| Image:: a.png\n",
            "|x|\n\n.. |x| image:: a.png\n",
        ),
    ] {
        let (capital, small) = (rst(capital), rst(small));
        assert_eq!(plain(&capital), plain(&small));
        assert_eq!(capital.diagnostics, small.diagnostics);
        assert!(!small.diagnostics.is_empty());
    }
}

#[test]
fn an_empty_comment_leaves_the_block_after_its_blank_line() {
    assert_eq!(
        plain(&rst("One.\n\n..\n\n   Quoted here\n\nTwo.\n\n..\n")),
        "One.\n\nQuoted here\n\nTwo."
    );
}

#[test]
fn an_empty_comment_leaves_the_marker_to_the_text_of_its_list_item() {
    assert_eq!(
        markdown(&rst("- ..\n\n  Kept\n- Next\n")),
        "- Kept\n\n- Next"
    );
}

#[test]
fn a_comment_still_takes_in_its_indented_lines() {
    assert_eq!(
        plain(&rst(
            "One.\n\n..\n   hidden\n\n   hidden too\n\n.. Hidden: word\n   hidden\n\nTwo.\n"
        )),
        "One.\n\nTwo."
    );
}

#[test]
fn a_csv_table_keeps_its_title_and_its_header_row() {
    let source =
        ".. CSV-Table:: My title\n   :header: \"H, A\",\"HB\"\n\n   1,2\n   3,4\n\nAfter.\n";
    assert_eq!(
        plain(&rst(source)),
        "My title\n\nH, A | HB\n1 | 2\n3 | 4\n\nAfter."
    );
}

#[test]
fn a_csv_table_without_a_title_or_a_header_holds_only_its_rows() {
    for options in ["", "   :header:\n"] {
        let source = format!(".. csv-table::\n{options}\n   1,2\n");
        assert_eq!(plain(&rst(&source)), "1 | 2");
    }
}

#[test]
fn a_csv_table_read_from_a_file_keeps_its_title_and_is_reported() {
    let document = rst(".. csv-table:: My title\n   :file: rows.csv\n\nAfter.\n");
    assert_eq!(plain(&document), "My title\n\nAfter.");
    assert_eq!(count_of(&document, "macro or directive"), 1);
}

#[test]
fn quotes_inside_a_csv_table_cell_are_kept_and_only_enclosing_ones_removed() {
    for (row, cells) in [
        (r#""say ""hi""","b, c", "d""#, r#"say "hi" | b, c | d"#),
        (r#"5" pipe, 6" pipe,"""#, r#"5" pipe | 6" pipe | "#),
        (r#""""quoted""", end"#, r#""quoted" | end"#),
    ] {
        let source = format!(".. csv-table::\n   :header: {row}\n\n   {row}\n");
        assert_eq!(plain(&rst(&source)), format!("{cells}\n{cells}").trim_end());
    }
}

#[test]
fn options_of_an_admonition_are_not_text() {
    for (source, text) in [
        (
            ".. note::\n   :class: x\n   :name: y\n\n   Body\n",
            "Note:\n\nBody",
        ),
        (
            ".. note:: Text\n   more\n   :class: x\n\n   Body\n",
            "Note:\n\nText more\n\nBody",
        ),
        (
            ".. note::\n   :class: x\n      y\n   :name: z\n\n   Body\n",
            "Note:\n\nBody",
        ),
        (
            ".. admonition:: Title\n   :class: x\n      y\n\n   Body\n",
            "Title\n\nBody",
        ),
        (
            ".. note::\n   - a\n   - b\n   :class: x\n\n   Body\n",
            "Note:\n\n• a\n\n• b\n\nBody",
        ),
        (
            ".. Tip::\n   Text\n   :class: x\n\nAfter\n",
            "Tip:\n\nText\n\nAfter",
        ),
    ] {
        assert_eq!(plain(&rst(source)), text, "{source}");
    }
}

#[test]
fn fields_of_an_admonition_that_are_no_options_stay_text() {
    for source in [
        ".. note::\n   :Dose: 5 mg\n\n   Body\n",
        ".. note::\n   :class: x\n   :Dose: 5 mg\n\n   Body\n",
        ".. note::\n\n   :class: 5 mg\n\n   Body\n",
    ] {
        let text = plain(&rst(source));
        assert!(text.contains("5 mg") && text.ends_with("Body"), "{text}");
    }
}

#[test]
fn a_title_that_continues_on_the_next_line_stays_one_title() {
    for (source, text) in [
        (
            ".. csv-table:: First\n   second\n   :header: \"H1\",\"H2\"\n\n   1,2\n",
            "First second\n\nH1 | H2\n1 | 2",
        ),
        (
            ".. admonition:: First\n   second\n   :class: x\n\n   Body\n",
            "First second\n\nBody",
        ),
        (
            ".. topic:: First\n      second\n\n   Body\n",
            "First second\n\nBody",
        ),
        (".. rubric:: First\n   - second\n", "First - second"),
    ] {
        assert_eq!(plain(&rst(source)), text, "{source}");
    }
}

#[test]
fn lines_under_a_title_without_a_blank_line_between_them_stay_content() {
    assert_eq!(
        plain(&rst(".. csv-table:: Title\n   1,2\n   3,4\n")),
        "Title\n\n1 | 2\n3 | 4"
    );
    assert_eq!(
        plain(&rst(".. admonition:: Title\n   Body\n")),
        "Title\n\nBody"
    );
    for table in [
        "=== ===\n   a   b\n   === ===",
        "+---+---+\n   | a | b |\n   +---+---+",
        "* - a\n     - b",
    ] {
        let text = plain(&rst(&format!(".. table:: Title\n   {table}\n\n   After\n")));
        assert!(text.starts_with("Title\n\n"), "{text}");
        assert!(text.ends_with("\n\nAfter"), "{text}");
    }
}

#[test]
fn a_csv_table_row_does_not_rescan_its_blanks_at_every_quote() {
    let quotes = 1 << 17;
    let cell = format!("{}x{}", " ".repeat(1 << 18), " y\"".repeat(quotes));
    let text = plain(&rst(&format!(".. csv-table::\n\n   a,\"\"{cell}\n")));
    assert!(text.starts_with("a | x"));
    assert_eq!(text.matches("y\"").count(), quotes);
}

#[test]
fn a_csv_table_is_split_at_its_own_delimiter_and_quote() {
    for (options, row, cells) in [
        (":delim: ;", "1;2,3;\"a;b\"", "1 | 2,3 | a;b"),
        (":delim: |", "1|\"a|b\"| c", "1 | a|b | c"),
        (":delim: space", "1  2 \"a b\"", "1 | 2 | a b"),
        (":delim: space", "a \"\" b", "a |  | b"),
        (":delim: space", "\"\" a", " | a"),
        (":delim: 59", "1;2", "1 | 2"),
        (":delim: U+3B", "1;2", "1 | 2"),
        (":delim: 0x3b", "1;2", "1 | 2"),
        (":delim: \\x3B", "1;2", "1 | 2"),
        (":delim: &#x3b;", "1;2", "1 | 2"),
        (":delim: x", "1x2", "1 | 2"),
        (":delim: \u{e9}", "1\u{e9}2", "1 | 2"),
        (":quote: '", "'a,b',\"c\",'it''s'", "a,b | \"c\" | it's"),
        (":quote: '\n   :delim: ;", "'a;b';c,d", "a;b | c,d"),
    ] {
        let source = format!(".. csv-table::\n   :header: {row}\n   {options}\n\n   {row}\n");
        let document = rst(&source);
        assert_eq!(plain(&document), format!("{cells}\n{cells}"), "{options}");
        assert!(diagnostic(&document, "table").is_none(), "{options}");
    }
}

#[test]
fn a_csv_table_option_that_cannot_be_followed_is_reported() {
    for (option, cells) in [
        (":delim: ;;", "1;;2 | 3"),
        (":delim:", "1;;2 | 3"),
        (":delim: tab", "1;;2,3"),
        (":delim: 0x110000", "1;;2 | 3"),
        (":quote: ab", "1;;2 | 3"),
        (":escape: \\", "1;;2 | 3"),
        (":keepspace:", "1;;2 | 3"),
        (":delim: 10", "1;;2 | 3"),
    ] {
        let document = rst(&format!(".. csv-table::\n   {option}\n\n   1;;2,3\n"));
        assert_eq!(plain(&document), cells, "{option}");
        assert_eq!(count_of(&document, "table"), 1, "{option}");
    }
}

#[test]
fn code_block_captions_and_sidebar_subtitles_are_kept() {
    for (captioned, bare, title) in [
        (
            ".. code-block:: python\n   :caption: Listing 1. Key setup\n\n   x = 1\n",
            ".. code-block:: python\n\n   x = 1\n",
            "**Listing 1. Key setup**",
        ),
        (
            ".. code:: python\n   :caption: Listing 1.\n      Key setup\n   :linenos:\n\n   x = 1\n",
            ".. code:: python\n\n   x = 1\n",
            "**Listing 1. Key setup**",
        ),
        (
            ".. graphviz::\n   :caption: Flow\n\n   digraph { a }\n",
            ".. graphviz::\n\n   digraph { a }\n",
            "**Flow**",
        ),
    ] {
        let expected = format!("{}\n\n{}", markdown(&rst(title)), markdown(&rst(bare)));
        assert_eq!(markdown(&rst(captioned)), expected, "{captioned}");
    }
    for subtitle in ["Read before wiring", "Read before\n      wiring"] {
        let text = format!(".. sidebar:: Title\n   :subtitle: {subtitle}\n\n   Body.\n");
        assert_eq!(
            markdown(&rst(&text)),
            "**Title**\n\n**Read before wiring**\n\nBody.",
            "{text}"
        );
    }
}

#[test]
fn a_caption_or_subtitle_on_the_next_line_has_no_leading_space() {
    for (text, expected) in [
        (
            ".. code-block:: python\n   :caption:\n      Next line\n      caption\n\n   x = 1\n",
            "**Next line caption**",
        ),
        (
            ".. sidebar:: Title\n   :subtitle:\n      Next line\n\n   Body.\n",
            "**Title**\n\n**Next line**",
        ),
    ] {
        let report = iqleb_core::rich_content::write_markdown(&rst(text)).unwrap();
        assert!(report.markdown.starts_with(expected), "{}", report.markdown);
        assert!(
            !report
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.construct == "styled boundary whitespace"),
            "{:?}",
            report.diagnostics
        );
    }
}
