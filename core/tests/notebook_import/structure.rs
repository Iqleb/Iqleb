use super::support::*;
use iqleb_core::OutputFormat;
use serde_json::json;

#[test]
fn cells_keep_their_order_across_kinds() {
    let document = read_value(&notebook(vec![
        markdown_cell("# First"),
        code_cell("x = 1", vec![stream("stdout", "out")]),
        raw_cell("raw text"),
        markdown_cell("last"),
    ]));
    assert_eq!(
        paragraph_texts(&document),
        ["First", "x = 1", "Output", "out", "raw text", "last"]
    );
}

#[test]
fn a_source_list_is_joined_like_a_source_string() {
    let listed =
        json!({"cell_type": "code", "metadata": {}, "outputs": [], "source": ["a = 1\n", "b = 2"]});
    let document = read_value(&notebook(vec![listed]));
    assert_eq!(paragraph_texts(&document), ["a = 1\nb = 2"]);
}

#[test]
fn raw_cells_become_one_plain_paragraph_per_block_of_text() {
    let document = read_value(&notebook(vec![raw_cell("one\ntwo\n\nthree")]));
    assert_eq!(paragraph_texts(&document), ["one\ntwo", "three"]);
}

#[test]
fn code_cells_are_fenced_with_the_kernel_language() {
    let book = notebook(vec![code_cell("x = 1", vec![])]);
    let markdown = convert_value(&book, OutputFormat::Markdown);
    assert!(markdown.contains("```python\nx = 1\n```"), "{markdown}");
}

#[test]
fn the_kernelspec_language_is_used_when_language_info_is_missing() {
    let mut book = notebook(vec![code_cell("1", vec![])]);
    book["metadata"] = json!({"kernelspec": {"language": "julia"}});
    let markdown = convert_value(&book, OutputFormat::Markdown);
    assert!(markdown.contains("```julia\n"), "{markdown}");
}

#[test]
fn an_unsafe_language_name_is_not_written_into_the_fence() {
    let mut book = notebook(vec![code_cell("1", vec![])]);
    book["metadata"] = json!({"language_info": {"name": "py thon`\n<script>"}});
    let markdown = convert_value(&book, OutputFormat::Markdown);
    assert!(markdown.starts_with("```\n1\n```"), "{markdown}");
}

#[test]
fn execution_counts_ids_and_tags_are_not_shown() {
    let book = json!({
        "nbformat": 4,
        "nbformat_minor": 5,
        "metadata": {},
        "cells": [{
            "cell_type": "code",
            "id": "cell-identifier",
            "execution_count": 42,
            "metadata": {"tags": ["hidden-tag"]},
            "outputs": [],
            "source": "x"
        }]
    });
    for target in TARGETS {
        let text = convert_value(&book, target);
        for hidden in ["cell-identifier", "hidden-tag", "42"] {
            assert!(!text.contains(hidden), "{target:?}: {text}");
        }
    }
}

#[test]
fn an_unknown_cell_type_is_dropped_and_counted() {
    let document = read_value(&notebook(vec![
        json!({"cell_type": "heading", "metadata": {}, "source": "old"}),
        markdown_cell("kept"),
    ]));
    assert_eq!(paragraph_texts(&document), ["kept"]);
    let message = diagnostic_message(&document, "cell type").expect("cell type diagnostic");
    assert!(message.starts_with("1 cell"), "{message}");
}

#[test]
fn any_nbformat_4_minor_version_is_read() {
    for minor in [0, 2, 5, 9] {
        let mut book = notebook(vec![markdown_cell("text")]);
        book["nbformat_minor"] = json!(minor);
        assert_eq!(paragraph_texts(&read_value(&book)), ["text"]);
    }
}

#[test]
fn a_utf8_byte_order_mark_is_accepted() {
    let mut bytes = b"\xEF\xBB\xBF".to_vec();
    bytes.extend(serde_json::to_vec(&notebook(vec![markdown_cell("text")])).unwrap());
    assert_eq!(paragraph_texts(&read_bytes(bytes).expect("read")), ["text"]);
}

#[test]
fn right_to_left_text_keeps_logical_order_and_direction() {
    let document = read_value(&notebook(vec![
        markdown_cell("مرحبا بالعالم"),
        raw_cell("שלום עולם"),
    ]));
    assert_eq!(paragraph_texts(&document), ["مرحبا بالعالم", "שלום עולם"]);
    let html = convert_value(
        &notebook(vec![markdown_cell("مرحبا بالعالم")]),
        OutputFormat::Html,
    );
    assert!(html.contains("<p dir=\"rtl\">مرحبا بالعالم</p>"), "{html}");
}

#[test]
fn the_title_comes_from_the_first_heading_or_the_file_name() {
    let html = convert_value(
        &notebook(vec![markdown_cell("# Heading title")]),
        OutputFormat::Html,
    );
    assert!(html.contains("<title>Heading title</title>"), "{html}");
    let html = convert_value(&notebook(vec![raw_cell("no heading")]), OutputFormat::Html);
    assert!(html.contains("<title>book</title>"), "{html}");
}
