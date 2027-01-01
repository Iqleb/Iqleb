use std::fs;
use std::path::{Path, PathBuf};

use iqleb_core::rich_content::{read_markdown, DocumentBlock, MarkdownReadError};

const BOUND: usize = 3_200_000;
const FENCE_LINES: usize = 190_000;

fn refusal() -> MarkdownReadError {
    MarkdownReadError::LimitExceeded {
        resource: "parser event (start, text or end token) count",
        limit: 200_000,
    }
}

fn span_with(byte: char, counted: usize) -> String {
    format!("` {} `\n", byte.to_string().repeat(counted - 3))
}

fn paragraph_texts(source: &str) -> Vec<String> {
    read_markdown(source)
        .expect("converts")
        .document
        .sections
        .iter()
        .flat_map(|section| &section.blocks)
        .filter_map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => {
                Some(paragraph.runs.iter().map(|run| run.text.as_str()).collect())
            }
            _ => None,
        })
        .collect()
}

fn converts(source: &str) {
    read_markdown(source).expect("converts");
}

fn refused(source: &str) {
    assert_eq!(read_markdown(source).expect_err("refused"), refusal());
}

#[test]
fn a_single_event_construct_at_the_bound_converts_to_the_same_text() {
    let source = span_with('[', BOUND);
    assert_eq!(paragraph_texts(&source), vec!["[".repeat(BOUND - 3)]);
}

#[test]
fn a_single_event_construct_one_past_the_bound_is_refused_with_the_event_sentence() {
    let error = read_markdown(&span_with('[', BOUND + 1)).expect_err("refused");
    assert_eq!(error, refusal());
    assert_eq!(error.kind(), "limit-exceeded");
    assert_eq!(
        error.to_string(),
        "Markdown parsing exceeded the parser event (start, text or end token) count limit of 200000"
    );
}

#[test]
fn every_counted_byte_class_hits_the_bound_exactly() {
    let glued =
        |byte: char, counted: usize| format!("`a{}`\n", byte.to_string().repeat(counted - 3));
    for byte in "*_".chars() {
        converts(&glued(byte, BOUND));
        refused(&glued(byte, BOUND + 1));
    }
    for byte in "\\[]<$|".chars() {
        converts(&span_with(byte, BOUND));
        refused(&span_with(byte, BOUND + 1));
    }
}

#[test]
fn uncounted_bytes_never_reach_the_bound() {
    for byte in ['a', '.', ')', ':', '{', '#', '=', '"', '\'', '%'] {
        converts(&span_with(byte, 2 * BOUND));
    }
}

#[test]
fn multibyte_neighbours_do_not_change_the_count() {
    let around = |brackets: usize| format!("`é{}é`\n", "[".repeat(brackets));
    converts(&around(BOUND - 3));
    refused(&around(BOUND - 2));
    converts(&format!("` {}`\n", "［".repeat(BOUND / 2)));
}

#[test]
fn a_digit_before_a_dot_or_parenthesis_is_counted() {
    for closer in ["1.", "9)"] {
        let pairs = |count: usize| format!("` {} `\n", closer.repeat(count));
        converts(&pairs(BOUND - 3));
        refused(&pairs(BOUND - 2));
    }
}

#[test]
fn a_dot_or_parenthesis_after_a_non_digit_is_not_counted() {
    converts(&format!("` {} `\n", "a.".repeat(BOUND)));
    converts(&format!("` {} `\n", ".)".repeat(BOUND)));
}

#[test]
fn each_non_blank_line_counts_once() {
    let lines = |count: usize| "[a]: x\n".repeat(count);
    converts(&lines(BOUND / 3));
    refused(&lines(BOUND / 3 + 1));
}

#[test]
fn blank_and_whitespace_only_lines_are_not_counted() {
    let flood = "\n \n\t\n  \t \n".repeat(BOUND / 2);
    converts(&format!("{flood}{}", span_with('[', BOUND)));
}

#[test]
fn the_count_is_shared_by_all_paragraphs() {
    let half = |counted| span_with('[', counted);
    converts(&format!("{}\n{}", half(BOUND / 2), half(BOUND / 2)));
    refused(&format!("{}\n{}", half(BOUND / 2), half(BOUND / 2 + 1)));
}

#[test]
fn lines_ending_in_carriage_returns_count_like_line_feeds() {
    let at = span_with('[', BOUND).replace('\n', "\r\n");
    converts(&at);
    refused(&span_with('[', BOUND + 1).replace('\n', "\r\n"));
    refused(&span_with('[', BOUND + 1).replace('\n', "\r"));
}

#[test]
fn a_leading_byte_order_mark_does_not_shift_the_bound() {
    converts(&format!("\u{feff}{}", span_with('[', BOUND)));
    refused(&format!("\u{feff}{}", span_with('[', BOUND + 1)));
}

fn fenced(marker: &str, lines: usize) -> String {
    format!(
        "{marker}\n{}{marker}\n",
        "[[[[[[[[[[[[[[[[[[[[\n".repeat(lines)
    )
}

#[test]
fn a_fenced_block_with_far_more_than_the_bound_converts() {
    converts(&fenced("```", FENCE_LINES));
    converts(&fenced("~~~", FENCE_LINES));
    converts(&fenced("````", FENCE_LINES));
}

#[test]
fn an_unclosed_fence_skips_to_the_end_like_the_parser_does() {
    let source = fenced("```", FENCE_LINES);
    converts(source.trim_end_matches("```\n"));
}

#[test]
fn blank_lines_inside_a_fence_do_not_end_it() {
    let body = format!(
        "{}\n\n{}",
        "[[[[[[[[[[[[[[[[[[[[\n".repeat(80_000),
        "[[[[[[[[[[[[[[[[[[[[\n".repeat(80_000)
    );
    converts(&format!("```\n{body}```\n"));
}

#[test]
fn a_shorter_or_different_marker_does_not_close_a_fence() {
    let body = "[[[[[[[[[[[[[[[[[[[[\n".repeat(FENCE_LINES);
    converts(&format!("````\n```\n{body}```\n~~~~\n{body}"));
    converts(&format!("~~~\n```\n{body}````\n{body}"));
    converts(&format!("```\n~~~\n{body}"));
}

#[test]
fn a_closer_indented_four_spaces_or_followed_by_text_does_not_close_a_fence() {
    let body = "[[[[[[[[[[[[[[[[[[[[\n".repeat(FENCE_LINES);
    converts(&format!("```\n    ```\n{body}"));
    converts(&format!("```\n``` x\n{body}"));
    converts(&format!("```\n\t```\n{body}"));
}

#[test]
fn a_closer_indented_up_to_three_spaces_closes_a_fence() {
    let after = span_with('[', BOUND + 1);
    refused(&format!("```\nx\n   ```\n{after}"));
    refused(&format!("```\nx\n```  \n{after}"));
    refused(&format!("```\nx\n`````\n{after}"));
}

#[test]
fn text_after_a_closed_fence_is_counted_to_the_bound() {
    let fence = "```\nx\n```\n";
    converts(&format!("{fence}{}", span_with('[', BOUND - 2)));
    refused(&format!("{fence}{}", span_with('[', BOUND - 1)));
}

#[test]
fn an_opener_with_a_backtick_in_its_info_string_is_not_a_fence() {
    refused(&format!("``` a`b `\n{}", span_with('[', BOUND)));
    converts(&format!(
        "~~~ a`b\n{}",
        "[[[[[[[[[[[[[[[[[[[[\n".repeat(FENCE_LINES)
    ));
}

#[test]
fn only_an_opener_indented_one_to_three_spaces_stops_later_fences_being_skipped() {
    let later = fenced("```", FENCE_LINES);
    for indent in [" ", "  ", "   "] {
        refused(&format!("{indent}```\nx\n{indent}```\n\n{later}"));
    }
    converts(&format!("    ```\n\n{later}"));
    converts(&format!("\tcode\n\t```\n\n{later}"));
}

#[test]
fn an_opener_of_two_markers_is_not_a_fence() {
    refused(&format!("``\n{}", span_with('[', BOUND)));
}

#[test]
fn an_indented_opener_does_not_hide_its_content() {
    for indent in [" ", "  ", "   "] {
        let body = "[[[[[[[[[[[[[[[[[[[[\n".repeat(FENCE_LINES);
        refused(&format!("{indent}```\n{body}{indent}```\n"));
    }
}

#[test]
fn an_opener_inside_a_quote_or_list_does_not_hide_its_content() {
    let body = "> [[[[[[[[[[[[[[[[[[[[\n".repeat(FENCE_LINES);
    refused(&format!("> ```\n{body}> ```\n"));
    let body = "  [[[[[[[[[[[[[[[[[[[[\n".repeat(FENCE_LINES);
    refused(&format!("- ```\n{body}  ```\n"));
}

#[test]
fn a_fence_after_a_line_that_starts_an_html_block_does_not_hide_its_content() {
    for opener in [
        "<div>",
        "  <div>",
        "- <div>",
        "> <div>",
        "1. <div>",
        "2) <div>",
        "[^1]: <div>",
        "- [ ] <div>",
        "- [x] <div>",
        "- [X] <div>",
        "* <div>",
        "+ <div>",
        "-\t<div>",
        "> - <div>",
        "<!-- c",
    ] {
        refused(&format!("{opener}\n{}", fenced("```", FENCE_LINES)));
    }
    refused(&format!("```\nx\n```\n<i>\n{}", fenced("```", FENCE_LINES)));
}

#[test]
fn a_less_than_sign_inside_a_line_does_not_stop_a_fence_being_skipped() {
    for line in [
        "a < b",
        "a > b",
        "a <b> c",
        "see [x](<u>) now",
        "1.5 < 2",
        "[link] <div>",
    ] {
        converts(&format!("{line}\n\n{}", fenced("```", FENCE_LINES)));
    }
}

#[test]
fn a_less_than_sign_inside_a_fence_does_not_disable_later_fences() {
    converts(&format!(
        "```\n<div>\n```\n\n{}",
        fenced("```", FENCE_LINES)
    ));
}

#[test]
fn a_fence_after_front_matter_delimiters_does_not_hide_its_content() {
    refused(&format!(
        "---\ntitle: x\n---\n\n{}",
        fenced("```", FENCE_LINES)
    ));
    refused(&format!(
        "+++\ntitle = 1\n+++\n\n{}",
        fenced("```", FENCE_LINES)
    ));
    converts(&format!("--\n\n{}", fenced("```", FENCE_LINES)));
}

#[test]
fn a_fence_that_looks_like_front_matter_content_cannot_hide_the_text_after_it() {
    refused(&format!("---\n```\n---\n\n{}", span_with('[', BOUND + 1)));
}

#[test]
fn a_fence_opened_at_an_indent_then_closed_by_a_flush_marker_cannot_swap_roles() {
    refused(&format!(
        "  ```\nx\n```\n{}```\n",
        span_with('[', BOUND + 1)
    ));
}

#[test]
fn the_repository_markdown_corpus_converts() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut stack: Vec<PathBuf> = vec![root.clone()];
    let mut checked = 0;
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).expect("read dir").flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                if !matches!(
                    name.as_str(),
                    "target" | "node_modules" | ".git" | "vendor" | "dist"
                ) {
                    stack.push(path);
                }
            } else if name.ends_with(".md") {
                let Ok(text) = fs::read_to_string(&path) else {
                    continue;
                };
                if let Err(error) = read_markdown(&text) {
                    assert!(
                        !matches!(error, MarkdownReadError::LimitExceeded { .. }),
                        "{} newly refused: {error}",
                        path.display()
                    );
                }
                checked += 1;
            }
        }
    }
    assert!(checked > 100, "{checked}");
}

fn units(unit: &str, count: usize, pad: &str) -> String {
    format!("` {}{pad} `\n", unit.repeat(count))
}

#[test]
fn counted_units_hit_the_bound_exactly() {
    for (unit, per_unit) in [
        ("~ ", 1),
        ("~~ ", 2),
        ("![", 2),
        ("&a", 1),
        ("&#", 1),
        ("- ", 1),
        ("+ ", 1),
        ("-\t", 1),
        ("+\t", 1),
    ] {
        let count = (BOUND - 3) / per_unit;
        let pad = "[".repeat((BOUND - 3) % per_unit);
        converts(&units(unit, count, &pad));
        refused(&units(unit, count, &format!("{pad}[")));
    }
}

#[test]
fn single_backticks_inside_a_longer_span_count_once_each() {
    let span = |single_backticks: usize| format!("`` {}``\n", "` ".repeat(single_backticks));
    converts(&span(BOUND - 3));
    refused(&span(BOUND - 2));
}

#[test]
fn free_runs_of_one_byte_never_reach_the_bound() {
    for byte in ['`', '~', '&', '-', '+', '!', '='] {
        converts(&format!("x {}\n", byte.to_string().repeat(2 * BOUND)));
    }
    converts(&units("!", 2 * BOUND, ""));
    converts(&units("& ", BOUND, ""));
    converts(&units("! ", BOUND, ""));
    converts(&units("~~~ ", BOUND / 2, ""));
    converts(&units("-", 2 * BOUND, ""));
}

#[test]
fn runs_with_blanks_on_both_sides_are_never_counted() {
    for mark in ['*', '_'] {
        converts(&format!("{}\n", mark.to_string().repeat(2 * BOUND)));
        converts(&format!("x {} y\n", mark.to_string().repeat(2 * BOUND)));
        converts(&format!("x\t{}\ty\n", mark.to_string().repeat(2 * BOUND)));
        converts(&format!("   {}\n", format!("{mark} ").repeat(BOUND)));
    }
}

#[test]
fn lines_cost_the_line_and_the_nodes_they_can_build() {
    let lines = |prefix: &str, line: &str, per_line: usize, extra: usize| {
        format!(
            "{prefix}{}{}",
            line.repeat(1000),
            span_with('[', BOUND - prefix.len() / 2 - per_line * 1000 + extra)
        )
    };
    for (prefix, line, per_line) in [
        ("", "***\n", 1),
        ("", "* * *\n", 1),
        ("", "a *** b\n", 1),
        ("", "a\t**\tb\n", 1),
        ("", "a\t**b\n", 3),
        ("", "a***\n", 4),
        ("", "***a\n", 4),
        ("", "*a*\n", 3),
        ("", "_a_\n", 3),
        ("x\n", "    ***\n", 1),
        ("", "> a\n", 2),
        ("", "a > b\n", 1),
        ("", "a -> b\n", 1),
        ("", "- > a\n", 3),
        ("", "1. > a\n", 3),
        ("", "> > a\n", 3),
    ] {
        converts(&lines(prefix, line, per_line, 0));
        refused(&lines(prefix, line, per_line, 1));
    }
}

fn fence_pairs(open: &str, close: &str, pairs: usize, extra: usize) -> String {
    format!(
        "{}{}",
        format!("{open}\n{close}\n").repeat(pairs),
        span_with('[', BOUND - 2 * pairs + extra)
    )
}

#[test]
fn the_opening_and_closing_line_of_a_skipped_fence_cost_one_each() {
    for (open, close) in [
        ("```", "```"),
        ("~~~", "~~~"),
        ("```a", "```"),
        ("````", "`````"),
        ("```", "   ```"),
    ] {
        converts(&fence_pairs(open, close, 1000, 0));
        refused(&fence_pairs(open, close, 1000, 1));
    }
}

#[test]
fn an_unclosed_skipped_fence_costs_its_opening_line() {
    let unclosed = format!("```\n{}", "[[[[[[[[[[[[[[[[[[[[\n".repeat(FENCE_LINES));
    converts(&format!("{}{unclosed}", span_with('[', BOUND - 1)));
    refused(&format!("{}{unclosed}", span_with('[', BOUND)));
}

#[test]
fn block_tags_in_an_html_block_cost_four_each_and_other_tags_one() {
    let lines = |line: &str, per_line: usize, extra: usize| {
        format!(
            "{}{}",
            line.repeat(1000),
            span_with('[', BOUND - per_line * 1000 + extra)
        )
    };
    for (line, per_line) in [
        ("<p>\n", 5),
        ("<p><p>\n", 9),
        ("  <td>x</td>\n", 9),
        ("<b>x</b>\n", 3),
        ("<p><b>\n", 6),
        ("<b><p>\n", 6),
        ("<B>x</B><P>\n", 7),
        ("<<p>\n", 6),
        ("x <b>\n", 2),
        ("x <b></b>\n", 3),
    ] {
        converts(&lines(line, per_line, 0));
        refused(&lines(line, per_line, 1));
    }
}

#[test]
fn a_blank_line_ends_the_html_block_weight() {
    let source = |extra: usize| {
        format!(
            "<p>\n\n{}{}",
            "x <p>\n".repeat(1000),
            span_with('[', BOUND - 5 - 2 * 1000 + extra)
        )
    };
    converts(&source(0));
    refused(&source(1));
}

#[test]
fn lines_after_the_start_of_an_html_block_keep_the_weight() {
    let source = |extra: usize| {
        format!(
            "<p>\n{}{}",
            "a <p>\n".repeat(1000),
            span_with('[', BOUND - 5 - 5 * 1000 + extra)
        )
    };
    converts(&source(0));
    refused(&source(1));
}

#[test]
fn inline_html_in_a_block_converts_up_to_the_old_thresholds() {
    let lines = format!(
        "<div>\n{}</div>\n",
        "<b>x</b> <i>y</i> <u>z</u>\n".repeat(150_000)
    );
    converts(&lines);
    let spans = format!("<p>{}</p>\n", "<b>x</b>".repeat(500_000));
    converts(&spans);
    let nested = format!(
        "<p>{}</p>\n",
        "x<sup>1</sup><a href=\"u\">x</a><span>s</span>".repeat(300_000)
    );
    converts(&nested);
}

fn html_block_of_inline_pairs(prefix: &str, prefix_cost: usize, extra: usize) -> String {
    const LINES: usize = 1000;
    const PAIRS: usize = 1500;
    let line = format!("{}\n", "<b>x</b>".repeat(PAIRS));
    let block_cost = prefix_cost + LINES * (1 + 2 * PAIRS);
    format!(
        "{prefix}{}\n{}",
        line.repeat(LINES),
        span_with('[', BOUND - block_cost + extra)
    )
}

#[test]
fn the_inline_tags_of_one_html_block_count_together_however_the_lines_are_split() {
    for (prefix, prefix_cost) in [("<div>\n", 5), ("<table>\n<tr><td>\n", 14)] {
        converts(&html_block_of_inline_pairs(prefix, prefix_cost, 0));
        refused(&html_block_of_inline_pairs(prefix, prefix_cost, 1));
    }
}

#[test]
fn block_level_tags_in_a_paragraph_that_does_not_start_an_html_block_cost_one_each() {
    const TAGS: usize = 150_000;
    let source = |extra: usize| {
        format!(
            "a{}\n\n{}",
            "<td>".repeat(TAGS),
            span_with('[', BOUND - (1 + TAGS) + extra)
        )
    };
    converts(&source(0));
    refused(&source(1));
}
