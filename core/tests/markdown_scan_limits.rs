use iqleb_core::rich_content::{read_markdown, MarkdownReadError};

use super::markdown_support::all_paragraph_texts;

#[test]
fn issue_1968_consecutive_footnote_definitions_over_the_limit_are_refused_by_the_scan() {
    let source = "[^1]: n\n".repeat(100_001);
    let error = read_markdown(&source).expect_err("over the limit");
    assert_eq!(
        error,
        MarkdownReadError::LimitExceeded {
            resource: "footnote definition count",
            limit: 100_000,
        }
    );
}

#[test]
fn issue_1968_lines_that_do_not_look_like_definitions_are_not_counted_as_definitions() {
    let source = format!(
        "```\n{}{}{}{}```\n",
        "    [^1]: n\n".repeat(40_000),
        "[^ 1]: n\n".repeat(40_000),
        "[^]: n\n".repeat(40_000),
        "[^1] n\n".repeat(40_000)
    );
    assert_eq!(
        read_markdown(&source).expect_err("refused by the label scan"),
        footnote_label_scan_error()
    );
}

#[test]
fn issue_1968_a_few_footnotes_convert_unchanged() {
    let report = read_markdown("a[^1] b[^2]\n\n[^1]: one\n[^2]: two\n").expect("converts");
    assert_eq!(report.document.sections[0].blocks.len(), 3);
}

fn footnote_definition_lines_with_endings(count: usize, ending: &str) -> String {
    let endings = if ending == "mixed" {
        ["\n", "\r", "\r\n"]
    } else {
        [ending; 3]
    };
    let lines: String = (0..count)
        .map(|index| format!("[^{index}]: x{}", endings[index % 3]))
        .collect();
    format!("```\n{lines}```\n")
}

fn footnote_limit_error() -> MarkdownReadError {
    MarkdownReadError::LimitExceeded {
        resource: "footnote definition count",
        limit: 100_000,
    }
}

#[test]
fn issue_2097_footnote_definition_lines_at_the_limit_convert_for_every_line_ending() {
    for ending in ["\n", "\r", "\r\n", "mixed"] {
        let report = read_markdown(&footnote_definition_lines_with_endings(100_000, ending))
            .unwrap_or_else(|error| panic!("{ending:?}: {error:?}"));
        assert_eq!(report.document.sections[0].blocks.len(), 1, "{ending:?}");
    }
}

#[test]
fn issue_2097_footnote_definition_lines_over_the_limit_are_refused_for_every_line_ending() {
    for ending in ["\n", "\r", "\r\n", "mixed"] {
        let error = read_markdown(&footnote_definition_lines_with_endings(100_001, ending))
            .expect_err(ending);
        assert_eq!(error, footnote_limit_error(), "{ending:?}");
        assert_eq!(error.kind(), "limit-exceeded");
    }
}

#[test]
fn issue_2097_other_unicode_separators_are_not_line_ends_for_the_footnote_scan() {
    for separator in ["\u{c}", "\u{b}", "\u{85}", "\u{2028}", "\u{2029}"] {
        let lines = format!("[^1]: x{separator}").repeat(100_001);
        read_markdown(&format!("```\n{lines}\n```\n"))
            .unwrap_or_else(|error| panic!("{separator:?}: {error:?}"));
    }
}

fn footnote_label_scan_error() -> MarkdownReadError {
    MarkdownReadError::LimitExceeded {
        resource: "bytes after lines that start with `[^` and follow a non-blank line",
        limit: 32 * 1024 * 1024 * 1024,
    }
}

fn footnote_label_lines_in_fence(padding: usize) -> String {
    format!(
        "```\n{}{}\n```\n",
        "[^\n".repeat(100_000),
        "x".repeat(padding)
    )
}

#[test]
fn issue_2111_unterminated_footnote_label_lines_are_refused_before_the_parser() {
    for ending in ["\n", "\r", "\r\n"] {
        let error =
            read_markdown(&format!("[^{ending}").repeat(500_000)).expect_err("over the bound");
        assert_eq!(error, footnote_label_scan_error(), "{ending:?}");
        assert_eq!(error.kind(), "limit-exceeded");
    }
}

#[test]
fn issue_2111_every_line_opening_shape_is_refused_before_the_parser() {
    for line in [
        "[^a\n", "[^ab c\n", "[^1]\n", "[^1] x\n", "[^[^\n", "  [^\n", "   [^\n", "    [^\n",
        "\t[^\n", "> [^\n", ">> [^\n", "a\n[^\n", "\n[^",
    ] {
        let error = read_markdown(&line.repeat(200_000)).expect_err(line);
        assert_eq!(error, footnote_label_scan_error(), "{line:?}");
    }
}

#[test]
fn issue_2111_label_lines_inside_a_fence_are_counted_like_footnote_definitions() {
    read_markdown(&footnote_label_lines_in_fence(193_590)).expect("just under the bound");
    let error = read_markdown(&footnote_label_lines_in_fence(193_591)).expect_err("just over");
    assert_eq!(error, footnote_label_scan_error());
}

#[test]
fn issue_2111_a_few_label_lines_convert_unchanged() {
    assert_eq!(
        all_paragraph_texts("a\n[^\nb\n[^x y\n> [^q\n> z\n\n[^1] ref\ntext[^1]\n\n[^1]: note\n"),
        vec!["a [^ b [^x y", "[^q z", "[^1] ref text[^1]", "note"]
    );
}

#[test]
fn issue_2111_label_lines_that_are_not_line_starts_are_not_counted() {
    read_markdown(&format!("```\n{}```\n", "a [^\n".repeat(90_000))).expect("mid-line in a fence");
    read_markdown(&format!("```\n{}\n```\n", "x[^".repeat(1_000_000))).expect("one long line");
}

#[test]
fn issue_2111_footnote_definitions_keep_their_own_bound() {
    read_markdown(&footnote_definition_lines_with_endings(99_000, "\n")).expect("99,000 convert");
}

#[test]
fn issue_2123_reference_led_paragraphs_convert() {
    let source = (0..30_000)
        .map(|index| {
            format!(
                "[^{}] The quick brown fox jumps over the lazy dog today.\n\n",
                index % 9
            )
        })
        .collect::<String>();
    assert_eq!(all_paragraph_texts(&source).len(), 30_000);
}

#[test]
fn issue_2123_regex_class_led_lines_convert() {
    let source = (0..30_000)
        .map(|index| format!("[^a-z]+ matches one or more non-letters, line {index}\n"))
        .collect::<String>();
    assert_eq!(all_paragraph_texts(&source).len(), 1);
}

#[test]
fn issue_2123_separated_openers_and_references_convert() {
    let source = format!("[^\n\n[^1] {}\n\n", "t".repeat(60)).repeat(16_000);
    assert_eq!(all_paragraph_texts(&source).len(), 32_000);
}

#[test]
fn issue_2123_a_consecutive_run_after_cheap_paragraphs_is_still_refused() {
    let source = format!(
        "{}{}",
        "[^1] text\n\n".repeat(20_000),
        "[^\n".repeat(500_000)
    );
    let error = read_markdown(&source).expect_err("over the bound");
    assert_eq!(error, footnote_label_scan_error());
}

#[test]
fn issue_2123_blank_separated_references_are_not_charged_for_every_line_ending() {
    for ending in ["\n", "\r\n", "\r"] {
        let source =
            format!("[^1] The quick brown fox jumps over the lazy dog today. The quick brown fox jumps over the lazy dog today. The quick brown fox jumps over the lazy dog today.{ending}{ending}")
                .repeat(30_000);
        assert_eq!(all_paragraph_texts(&source).len(), 30_000, "{ending:?}");
    }
}

#[test]
fn issue_2123_consecutive_reference_lines_are_refused_for_every_line_ending() {
    for ending in ["\n", "\r\n", "\r"] {
        let error = read_markdown(&format!("[^1] text{ending}").repeat(100_000))
            .expect_err("over the bound");
        assert_eq!(error, footnote_label_scan_error(), "{ending:?}");
    }
}

fn numbered_definitions(count: usize) -> String {
    (0..count).map(|index| format!("[^{index}]: n\n")).collect()
}

fn ordinary_paragraphs(bytes: usize) -> String {
    let paragraph = format!(
        "{}\n\n",
        "The quick brown fox jumps over the lazy dog. ".repeat(20)
    );
    paragraph.repeat(bytes / paragraph.len())
}

#[test]
fn issue_2121_definitions_before_a_large_tail_are_refused_by_the_scan_budget() {
    let source = format!(
        "{}{}",
        numbered_definitions(20_000),
        ordinary_paragraphs(2 * 1024 * 1024)
    );
    let error = read_markdown(&source).expect_err("over the bound");
    assert_eq!(error, footnote_label_scan_error());
    assert_eq!(error.kind(), "limit-exceeded");
}

#[test]
fn issue_2121_definitions_before_a_32_mib_tail_are_refused_by_the_scan_budget() {
    let source = format!(
        "{}{}",
        numbered_definitions(20_000),
        ordinary_paragraphs(32 * 1024 * 1024)
    );
    let error = read_markdown(&source).expect_err("over the bound");
    assert_eq!(error, footnote_label_scan_error());
}

#[test]
fn issue_2121_definitions_each_following_a_text_line_are_charged_for_the_tail() {
    let source = format!(
        "{}{}",
        (0..20_000)
            .map(|index| format!("x\n[^{index}]: n\n"))
            .collect::<String>(),
        ordinary_paragraphs(2 * 1024 * 1024)
    );
    assert_eq!(
        read_markdown(&source).expect_err("over the bound"),
        footnote_label_scan_error()
    );
}

#[test]
fn issue_2121_a_book_with_a_few_hundred_definitions_converts() {
    let source = format!(
        "{}{}{}",
        (0..300)
            .map(|index| format!("text[^{index}] more\n\n"))
            .collect::<String>(),
        ordinary_paragraphs(5 * 1024 * 1024),
        (0..300)
            .map(|index| format!("[^{index}]: note {index}\n\n"))
            .collect::<String>()
    );
    read_markdown(&source).expect("converts");
}

#[test]
fn issue_2121_definitions_after_the_text_or_separated_by_blank_lines_convert() {
    let tail = ordinary_paragraphs(2 * 1024 * 1024);
    read_markdown(&format!("{tail}{}", numbered_definitions(20_000))).expect("definitions last");
    let separated = (0..20_000)
        .map(|index| format!("[^{index}]: n\n\n"))
        .collect::<String>();
    read_markdown(&format!("{separated}{tail}")).expect("blank-separated definitions");
}

#[test]
fn issue_2121_definitions_inside_the_bound_convert() {
    let source = format!(
        "{}{}",
        numbered_definitions(8_000),
        ordinary_paragraphs(4 * 1024 * 1024 - 1_000_000)
    );
    read_markdown(&source).expect("inside the bound");
}

fn long_definition_run_error() -> MarkdownReadError {
    MarkdownReadError::LimitExceeded {
        resource: "bytes from each footnote definition line to the end of its run of consecutive definitions",
        limit: 64 * 1024 * 1024 * 1024,
    }
}

fn long_definition_lines(count: usize, width: usize, ending: &str) -> String {
    let body = "x".repeat(width);
    format!("Intro paragraph.{ending}")
        + &(0..count)
            .map(|index| format!("[^{index}]: {body}{ending}"))
            .collect::<String>()
}

#[test]
fn issue_2121_long_definition_lines_in_one_run_are_refused_for_every_line_ending() {
    for ending in ["\n", "\r\n", "\r"] {
        let error =
            read_markdown(&long_definition_lines(99_000, 600, ending)).expect_err("over the bound");
        assert_eq!(error, long_definition_run_error(), "{ending:?}");
        assert_eq!(error.kind(), "limit-exceeded");
    }
}

#[test]
fn issue_2121_indented_long_definition_lines_in_one_run_are_refused() {
    for indent in [" ", "  ", "   "] {
        let body = "x".repeat(600);
        let source = format!(
            "Intro.\n{}",
            format!("{indent}[^1]: {body}\n").repeat(40_000)
        );
        assert_eq!(
            read_markdown(&source).expect_err("over the bound"),
            long_definition_run_error(),
            "{indent:?}"
        );
    }
}

#[test]
fn issue_2121_long_definition_lines_inside_the_bound_convert() {
    read_markdown(&long_definition_lines(30_000, 40, "\n")).expect("inside the bound");
    read_markdown(&long_definition_lines(300, 20_000, "\n")).expect("few long definitions");
}

#[test]
fn issue_2121_a_text_line_between_long_definitions_does_not_hide_the_work() {
    let body = "x".repeat(600);
    let source = format!(
        "{}{}",
        format!("[^1]: {body}\nt\n").repeat(50_000),
        ordinary_paragraphs(1024 * 1024)
    );
    assert_eq!(
        read_markdown(&source).expect_err("over the bound"),
        footnote_label_scan_error()
    );
}
