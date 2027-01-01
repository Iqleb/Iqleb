#![cfg(target_os = "linux")]

use crate::common::address_space::cap_address_space_above_current;
use crate::common::options::options_for;
use std::path::Path;
use std::process::Command;

use iqleb_core::{convert, inspect, OutputFormat};

const CHILD_ENV: &str = "IQLEB_MARKDOWN_TREE_BOUND_CHILD";
const REFUSAL_HEADROOM: u64 = 400 * 1024 * 1024;
const CONVERTS_HEADROOM: u64 = 500 * 1024 * 1024;
const BOUND: usize = 3_200_000;
const WORST_CASE_HEADROOM: u64 = 700 * 1024 * 1024;
const SENTENCE: &str = "count limit of 200000";

fn in_child(name: &str, source: &str, refused: bool, headroom: u64) {
    in_child_expecting(name, source, refused, headroom, SENTENCE);
}

fn in_child_expecting(name: &str, source: &str, refused: bool, headroom: u64, sentence: &str) {
    if let Ok(path) = std::env::var(CHILD_ENV) {
        cap_address_space_above_current(headroom);
        let input = Path::new(&path);
        let dir = tempfile::tempdir().unwrap();
        let results = [
            ("docx", OutputFormat::Docx),
            ("txt", OutputFormat::PlainText),
        ]
        .map(|(extension, to)| {
            let options = options_for(to);
            convert(
                input,
                &dir.path().join(format!("out.{extension}")),
                &options,
                |_| {},
            )
            .map(|_| ())
        });
        for result in results {
            check(result, refused, sentence);
        }
        check(inspect(input, None).map(|_| ()), refused, sentence);
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("input.md");
    std::fs::write(&path, source).unwrap();
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .env(CHILD_ENV, &path)
        .output()
        .unwrap();
    assert!(
        crate::common::passed_one_test(&output),
        "{name} did not finish cleanly ({:?}):\n{}{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn check(result: Result<(), iqleb_core::IqlebError>, refused: bool, sentence: &str) {
    match (result, refused) {
        (Err(error), true) => {
            let message = error.to_string();
            assert!(message.contains(sentence), "{message}");
        }
        (Ok(()), false) => {}
        (other, _) => panic!("unexpected result {other:?}"),
    }
}

fn refused_class(name: &str, unit: &str, count: usize) {
    in_child(name, &unit.repeat(count), true, REFUSAL_HEADROOM);
}

#[test]
fn a_paragraph_of_link_openers_is_refused_before_its_tree_is_built() {
    refused_class(
        "markdown_tree_bound_memory::a_paragraph_of_link_openers_is_refused_before_its_tree_is_built",
        "[",
        24_000_000,
    );
}

#[test]
fn a_paragraph_of_emphasis_openers_is_refused_before_its_tree_is_built() {
    refused_class(
        "markdown_tree_bound_memory::a_paragraph_of_emphasis_openers_is_refused_before_its_tree_is_built",
        "*a ",
        8_000_000,
    );
}

#[test]
fn a_paragraph_of_image_openers_is_refused_before_its_tree_is_built() {
    refused_class(
        "markdown_tree_bound_memory::a_paragraph_of_image_openers_is_refused_before_its_tree_is_built",
        "[![",
        8_000_000,
    );
}

#[test]
fn a_paragraph_of_entities_is_refused_before_its_tree_is_built() {
    refused_class(
        "markdown_tree_bound_memory::a_paragraph_of_entities_is_refused_before_its_tree_is_built",
        "&amp;",
        8_000_000,
    );
}

#[test]
fn the_largest_accepted_input_of_one_character_lines_is_refused_before_its_tree_is_built() {
    refused_class(
        "markdown_tree_bound_memory::the_largest_accepted_input_of_one_character_lines_is_refused_before_its_tree_is_built",
        "a\n",
        32 * 1024 * 1024,
    );
}

#[test]
fn the_largest_accepted_input_of_one_character_paragraphs_is_refused_before_its_tree_is_built() {
    refused_class(
        "markdown_tree_bound_memory::the_largest_accepted_input_of_one_character_paragraphs_is_refused_before_its_tree_is_built",
        "a\n\n",
        64 * 1024 * 1024 / 3,
    );
}

#[test]
fn a_run_of_empty_fenced_blocks_is_refused_before_its_tree_is_built() {
    refused_class(
        "markdown_tree_bound_memory::a_run_of_empty_fenced_blocks_is_refused_before_its_tree_is_built",
        "```\n```\n",
        63 * 1024 * 1024 / 8,
    );
}

#[test]
fn html_table_rows_at_the_bound_stay_under_the_cap() {
    let row = format!("<tr>{}</tr>\n", "<td>x</td>".repeat(16));
    let source = format!("<table>\n{}", row.repeat((BOUND - 5) / (8 * 16 + 9)));
    in_child_expecting(
        "markdown_tree_bound_memory::html_table_rows_at_the_bound_stay_under_the_cap",
        &source,
        true,
        WORST_CASE_HEADROOM,
        "limit of 200000",
    );
}

#[test]
fn html_table_rows_that_fit_the_bound_without_the_tag_weight_are_refused_early() {
    let row = format!("<tr>{}</tr>\n", "<td>x</td>".repeat(16));
    let source = format!("<table>\n{}", row.repeat((BOUND - 5) / (2 * 16 + 3)));
    in_child_expecting(
        "markdown_tree_bound_memory::html_table_rows_that_fit_the_bound_without_the_tag_weight_are_refused_early",
        &source,
        true,
        WORST_CASE_HEADROOM,
        "limit of 200000",
    );
}

fn padded_to_the_input_limit(links: &str) -> String {
    let padding = (64 * 1024 * 1024 - links.len() - 3) / 5;
    format!("{links}\n\n{}\n", "word ".repeat(padding))
}

#[test]
fn titled_links_at_the_bound_with_padding_to_the_input_limit_stay_under_the_cap() {
    in_child_expecting(
        "markdown_tree_bound_memory::titled_links_at_the_bound_with_padding_to_the_input_limit_stay_under_the_cap",
        &padded_to_the_input_limit(&"[a](b 'c') ".repeat(1_596_000)),
        true,
        WORST_CASE_HEADROOM,
        "limit of 200000",
    );
}

#[test]
fn titled_links_over_the_bound_with_padding_to_the_input_limit_are_refused_early() {
    in_child(
        "markdown_tree_bound_memory::titled_links_over_the_bound_with_padding_to_the_input_limit_are_refused_early",
        &padded_to_the_input_limit(&"[a](b 'c') ".repeat(3_200_000)),
        true,
        WORST_CASE_HEADROOM,
    );
}

#[test]
fn inline_html_spans_at_the_bound_with_padding_to_the_input_limit_stay_under_the_cap() {
    in_child_expecting(
        "markdown_tree_bound_memory::inline_html_spans_at_the_bound_with_padding_to_the_input_limit_stay_under_the_cap",
        &padded_to_the_input_limit(&format!("<p>{}</p>", "<b>x</b>".repeat(1_590_000))),
        true,
        WORST_CASE_HEADROOM,
        "model text",
    );
}

#[test]
fn one_paragraph_per_line_at_the_bound_stays_under_the_cap() {
    in_child(
        "markdown_tree_bound_memory::one_paragraph_per_line_at_the_bound_stays_under_the_cap",
        &"a\n\n".repeat(BOUND),
        true,
        WORST_CASE_HEADROOM,
    );
}

#[test]
fn nested_quote_markers_are_refused_before_their_tree_is_built() {
    refused_class(
        "markdown_tree_bound_memory::nested_quote_markers_are_refused_before_their_tree_is_built",
        "> ",
        12_000_000,
    );
}

#[test]
fn nested_list_markers_are_refused_before_their_tree_is_built() {
    refused_class(
        "markdown_tree_bound_memory::nested_list_markers_are_refused_before_their_tree_is_built",
        "- ",
        12_000_000,
    );
}

#[test]
fn a_table_row_of_empty_cells_is_refused_before_its_tree_is_built() {
    let row = |cell: &str, count: usize| format!("{}|\n", cell.repeat(count));
    let source = format!("{}{}", row("|a", 6_000_000), row("|-", 6_000_000));
    in_child(
        "markdown_tree_bound_memory::a_table_row_of_empty_cells_is_refused_before_its_tree_is_built",
        &source,
        true,
        REFUSAL_HEADROOM,
    );
}

#[test]
fn a_paragraph_at_the_bound_converts_and_inspects_under_the_same_cap() {
    let source = format!("` {} `\n", "[".repeat(BOUND - 3));
    in_child(
        "markdown_tree_bound_memory::a_paragraph_at_the_bound_converts_and_inspects_under_the_same_cap",
        &source,
        false,
        CONVERTS_HEADROOM,
    );
}
