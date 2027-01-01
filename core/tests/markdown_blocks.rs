use crate::common;

use common::markdown_lists::{block_texts, LIST_ITEM_BLOCK_CASES, NESTED_LIST_CASES};
use common::rich::docx_part_of_markdown;
use iqleb_core::rich_content::{
    read_markdown, write_markdown, Document, DocumentBlock, ListItem, PreviewBlockKind,
};

use super::markdown_support::{
    all_paragraph_texts, assert_no_list_diagnostic, blocks, code_run, markdown_of,
    paragraph_document, paragraph_text, plain_paragraph_texts, plain_run, table_document,
};

#[test]
fn nested_list_items_preserve_plain_paragraphs_in_source_order() {
    for (name, markdown, expected) in NESTED_LIST_CASES {
        let report = read_markdown(markdown).expect("nested Markdown list");
        let expected = expected
            .iter()
            .map(|text| (*text).to_owned())
            .collect::<Vec<_>>();

        assert_eq!(plain_paragraph_texts(&report.document), expected, "{name}");
        assert_no_list_diagnostic(&report.document.diagnostics);
    }
}

#[test]
fn list_item_text_precedes_nested_blocks_in_source_order() {
    for (name, markdown, expected) in LIST_ITEM_BLOCK_CASES {
        let report = read_markdown(markdown).expect("Markdown list with nested blocks");

        assert_eq!(block_texts(&report.document), *expected, "{name}");
        assert_no_list_diagnostic(&report.document.diagnostics);
    }
}

#[test]
fn inline_markup_opening_text_after_nested_block_in_tight_list_item_keeps_style() {
    let markdown = "- Run:\n  ```\n  make\n  ```\n  **Then** read [the guide](https://example.com).\n- Done.\n";

    let report = read_markdown(markdown).expect("tight list item with nested code block");

    assert!(!report
        .document
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.construct == "inline markup outside a paragraph"));
    let then = blocks(&report.document)
        .iter()
        .find_map(|block| match block {
            DocumentBlock::Paragraph(paragraph)
                if paragraph_text(paragraph).starts_with("Then") =>
            {
                Some(paragraph)
            }
            _ => None,
        })
        .expect("paragraph after the code block");
    assert!(then
        .runs
        .iter()
        .any(|run| run.text == "Then" && run.style.bold));
    assert!(then
        .runs
        .iter()
        .any(|run| run.text == "the guide" && run.link.is_some()));
}

#[test]
fn tight_list_items_keep_inline_html_and_rules_in_ordered_and_nested_lists() {
    let report = read_markdown("- one<br>two <span>x</span>\n- next\n").expect("inline html");
    assert_eq!(
        plain_paragraph_texts(&report.document),
        ["one\ntwo x", "next"]
    );
    for markdown in [
        "1. Step one\n   ***\n   Step two\n2. Next\n",
        "- outer\n  - Step one\n    ***\n    Step two\n- Next\n",
    ] {
        let report = read_markdown(markdown).expect("rule in list");
        let texts = plain_paragraph_texts(&report.document);
        assert!(texts.iter().any(|text| text == "Step one"), "{texts:?}");
        assert!(texts.iter().any(|text| text == "Step two"), "{texts:?}");
    }
}

fn code_block_texts(markdown: &str) -> Vec<String> {
    use pulldown_cmark::{Event, Parser, Tag, TagEnd};
    let mut blocks = Vec::new();
    let mut open = false;
    for event in Parser::new(markdown) {
        match event {
            Event::Start(Tag::CodeBlock(_)) => {
                open = true;
                blocks.push(String::new());
            }
            Event::End(TagEnd::CodeBlock) => {
                open = false;
                let block = blocks.last_mut().unwrap();
                if block.ends_with('\n') {
                    block.pop();
                }
            }
            Event::Text(text) if open => blocks.last_mut().unwrap().push_str(&text),
            _ => {}
        }
    }
    blocks
}

fn code_paragraph_document(text: &str, list: Option<ListItem>) -> Document {
    let mut document = paragraph_document(vec![code_run(text, false, false)]);
    if let DocumentBlock::Paragraph(paragraph) = &mut document.sections[0].blocks[0] {
        paragraph.list = list;
    }
    document
}

fn assert_code_block_round_trips(text: &str) -> String {
    let document = code_paragraph_document(text, None);
    let markdown = write_markdown(&document).expect("write").markdown;
    let expected = text.replace("\r\n", "\n").replace('\r', "\n");
    assert_eq!(
        code_block_texts(&markdown),
        vec![expected.clone()],
        "{markdown:?}"
    );
    let reread = read_markdown(&markdown).expect("re-read").document;
    match blocks(&reread) {
        [DocumentBlock::Paragraph(paragraph)] => {
            assert_eq!(paragraph_text(paragraph), expected, "{markdown:?}");
            assert_eq!(paragraph.runs[0].style.name.as_deref(), Some("code"));
        }
        other => panic!("unexpected blocks {other:?} for {markdown:?}"),
    }
    markdown
}

#[test]
fn issue_1713_markdown_code_block_survives_docx_model_to_markdown() {
    let source = "Run:\n\n```sh\nfor f in *.txt; do\n  echo \"$f\"\ndone\n```\n";
    let document = read_markdown(source).expect("read").document;
    let markdown = write_markdown(&document).expect("write").markdown;
    assert_eq!(
        markdown,
        "Run:\n\n```\nfor f in *.txt; do\n  echo \"$f\"\ndone\n```\n"
    );
}

#[test]
fn issue_1713_fence_outgrows_backtick_runs_in_the_code() {
    let three = assert_code_block_round_trips("a\n```\nb");
    assert!(three.starts_with("````\n"), "{three:?}");
    let five = assert_code_block_round_trips("a\n`````\nb\n```");
    assert!(five.starts_with("``````\n"), "{five:?}");
    assert_code_block_round_trips("`\n``\n```\n````");
    assert_code_block_round_trips("x\n```\n  ```\n~~~");
}

#[test]
fn issue_1713_blank_indented_tab_and_line_ending_lines_survive() {
    for text in [
        "a\n\nb",
        "a\n  b\n    c",
        "\n\na\nb",
        "a\nb\n",
        "a\nb\n\n",
        "a\n \nb",
        "a\n\tb\n\t\tc",
        "a\r\nb\r\n  c",
        "a\rb",
        "  lead\nx",
        "x  \ny  ",
        "~~~\n``` x\n~~~",
        "    four\nx",
    ] {
        assert_code_block_round_trips(text);
    }
}

#[test]
fn issue_1713_single_line_and_mixed_code_stay_inline() {
    let single = markdown_of(vec![code_run(" code ", false, false)]);
    assert_eq!(single, "`  code  `\n");
    let trailing_break = markdown_of(vec![code_run("echo hi\n", false, false)]);
    assert_eq!(trailing_break, "`echo hi`\n");
    let sentence = markdown_of(vec![
        plain_run("Run "),
        code_run("ls", false, false),
        plain_run(" now"),
    ]);
    assert_eq!(sentence, "Run `ls` now\n");
    let broken = markdown_of(vec![
        plain_run("Run "),
        code_run("a\nb", false, false),
        plain_run(" now"),
    ]);
    assert_eq!(broken, "Run `a b` now\n");
}

#[test]
fn issue_1713_list_item_code_block_is_indented_under_its_marker() {
    let item = ListItem {
        level: 0,
        number: None,
        marker: "-".into(),
    };
    let document = code_paragraph_document("a\n\n  b", Some(item));
    let markdown = write_markdown(&document).expect("write").markdown;
    assert_eq!(code_block_texts(&markdown), ["a\n\n  b"], "{markdown:?}");
    assert!(markdown.starts_with("- ```\n  a\n"), "{markdown:?}");
}

#[test]
fn issue_1713_table_cell_code_keeps_the_inline_span() {
    let document = table_document(vec![code_run("a\nb", false, false)]);
    let markdown = write_markdown(&document).expect("write").markdown;
    assert!(markdown.contains("| `a b` |"), "{markdown:?}");
    assert!(code_block_texts(&markdown).is_empty());
}

#[test]
fn issue_1713_large_code_block_is_written_in_linear_time() {
    let mut seconds = Vec::new();
    for lines in [25_000usize, 50_000, 100_000] {
        let text = (0..lines)
            .map(|line| format!("  line {line} `x`"))
            .collect::<Vec<_>>()
            .join("\n");
        let document = code_paragraph_document(&text, None);
        let started = std::time::Instant::now();
        let markdown = write_markdown(&document).expect("write").markdown;
        seconds.push(started.elapsed().as_secs_f64());
        assert_eq!(code_block_texts(&markdown), [text]);
        eprintln!("{lines} lines: {:.4}s", seconds.last().unwrap());
    }
    assert!(seconds[2] < seconds[0].max(0.005) * 12.0, "{seconds:?}");
}

#[test]
fn issue_1993_atx_closing_sequence_accepts_tabs() {
    for (source, expected) in [
        ("# foo ##\t\n", "foo"),
        ("# foo\t##\n", "foo"),
        ("# foo ## \t\n", "foo"),
        ("## bar ## \t \n", "bar"),
        ("## foo ###   \n", "foo"),
        ("# foo#\n", "foo#"),
        ("# foo \\##\n", "foo ##"),
        ("### foo ### b\n", "foo ### b"),
        ("#\tfoo\n", "foo"),
        ("#\tfoo\t#\n", "foo"),
        ("# foo\t\n", "foo"),
        ("# *foo* ##\t\n", "foo"),
        ("# `a\t` ##\t\n", "a\t"),
        ("> # foo ##\t\n", "foo"),
        ("- # foo ##\t\n", "foo"),
    ] {
        assert_eq!(all_paragraph_texts(source), vec![expected], "{source:?}");
    }
    let empty = all_paragraph_texts("#\n");
    for source in ["# ##\t\n", "# #\n", "#\t#\t\n"] {
        assert_eq!(all_paragraph_texts(source), empty, "{source:?}");
    }
}

#[test]
fn issue_2780_atx_heading_text_keeps_hashes_that_are_not_the_closing_sequence() {
    for (source, expected) in [
        ("# C# ##\n", "C#"),
        ("## Rank \\# ##\n", "Rank #"),
        ("# a # #\n", "a #"),
        ("# F# #\n", "F#"),
        ("# C# ##\t\n", "C#"),
        ("# C#\t##\n", "C#"),
        ("# a #\t#\n", "a #"),
        ("# a #\t #\n", "a #"),
        ("## Item &#35; ##\n", "Item #"),
        ("# foo ##\t\n", "foo"),
        ("# foo\t##\n", "foo"),
        ("### foo ### b\n", "foo ### b"),
        ("> # C# ##\n", "C#"),
    ] {
        assert_eq!(all_paragraph_texts(source), vec![expected], "{source:?}");
    }
    let empty = all_paragraph_texts("#\n");
    for source in ["# ##\t\n", "# ##\n", "#\t#\t\n"] {
        assert_eq!(all_paragraph_texts(source), empty, "{source:?}");
    }
}

fn alert_texts(source: &str) -> Vec<String> {
    plain_paragraph_texts(&read_markdown(source).expect("alert Markdown").document)
}

#[test]
fn issue_1744_alert_type_is_kept_before_the_alert_text() {
    assert_eq!(
        alert_texts("> [!WARNING]\n> Urgent.\n"),
        ["Warning:", "Urgent."]
    );
}

#[test]
fn issue_1744_all_five_alert_types_are_kept() {
    for (marker, title) in [
        ("NOTE", "Note:"),
        ("TIP", "Tip:"),
        ("IMPORTANT", "Important:"),
        ("WARNING", "Warning:"),
        ("CAUTION", "Caution:"),
    ] {
        assert_eq!(
            alert_texts(&format!("> [!{marker}]\n> Body.\n")),
            [title, "Body."],
            "{marker}"
        );
    }
}

#[test]
fn issue_1744_alert_type_reaches_docx() {
    let xml = docx_part_of_markdown("> [!CAUTION]\n> Negative.\n", "word/document.xml");
    let caution = xml.find(">Caution:<").expect("type word");
    assert!(caution < xml.find(">Negative.<").expect("alert text"));
}

#[test]
fn issue_1744_empty_alert_keeps_its_type() {
    assert_eq!(alert_texts("> [!NOTE]\n"), ["Note:"]);
}

#[test]
fn issue_1744_multi_paragraph_alert_has_one_type_paragraph() {
    assert_eq!(
        alert_texts("> [!TIP]\n> one\n>\n> two\n"),
        ["Tip:", "one", "two"]
    );
}

#[test]
fn issue_1744_alert_with_nested_content_keeps_its_content() {
    assert_eq!(
        alert_texts("> [!TIP]\n> - a\n> - b\n>\n> ```\n> code\n> ```\n>\n> > inner\n"),
        ["Tip:", "a", "b", "code", "inner"]
    );
}

#[test]
fn issue_1744_alert_in_a_list_item_and_in_a_quote_is_typed() {
    assert_eq!(
        alert_texts("- item\n\n  > [!NOTE]\n  > in list\n"),
        ["item", "Note:", "in list"]
    );
    assert_eq!(
        alert_texts("> outer\n>\n> > [!NOTE]\n> > inner\n"),
        ["outer", "Note:", "inner"]
    );
}

#[test]
fn issue_1744_alert_keeps_the_single_block_quote_warning() {
    let report = read_markdown("> [!NOTE]\n> a\n\nplain\n").expect("alert Markdown");
    let texts = plain_paragraph_texts(&report.document);
    assert_eq!(texts, ["Note:", "a", "plain"]);
    assert_eq!(
        report
            .document
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.construct == "block quote")
            .count(),
        1
    );
}

#[test]
fn issue_1744_non_alert_quotes_are_unchanged() {
    assert_eq!(alert_texts("> plain quote\n"), ["plain quote"]);
    assert_eq!(
        alert_texts("> [!note] Obsidian title\n> body\n"),
        ["[!note] Obsidian title body"]
    );
    assert_eq!(
        alert_texts("> text\n> [!NOTE]\n> not first\n"),
        ["text [!NOTE] not first"]
    );
    assert_eq!(
        alert_texts("> [!NOTE] trailing\n> body\n"),
        ["[!NOTE] trailing body"]
    );
}

#[test]
fn issue_1744_alert_marker_is_case_insensitive() {
    assert_eq!(alert_texts("> [!note]\n> lower\n"), ["Note:", "lower"]);
    assert_eq!(
        alert_texts("> [!Warning]\n> mixed\n"),
        ["Warning:", "mixed"]
    );
}

#[test]
fn issue_1744_alert_title_takes_the_quote_role() {
    let report = read_markdown("> [!NOTE]\n> a\n\nplain\n").expect("alert Markdown");
    assert_eq!(
        report.preview_roles,
        [
            (PreviewBlockKind::Quote, None),
            (PreviewBlockKind::Quote, None),
            (PreviewBlockKind::Paragraph, None)
        ]
    );
}

#[test]
fn issue_1744_alert_after_tight_list_text_keeps_the_text() {
    assert_eq!(
        alert_texts("- text\n  > [!NOTE]\n  > x\n"),
        ["text", "Note:", "x"]
    );
    assert_eq!(alert_texts("- > [!TIP]\n  > x\n"), ["Tip:", "x"]);
}
