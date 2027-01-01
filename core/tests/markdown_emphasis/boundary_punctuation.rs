use super::super::markdown_support::{
    paragraph_document, plain_run, styled_run, table_document, word,
};
use super::support::*;
use iqleb_core::rich_content::{
    read_markdown, write_markdown, DiagnosticAction, Document, FidelityImpact, Link, Run,
};

#[test]
fn adjacent_emphasis_transitions_and_styled_whitespace_are_explicit() {
    let document = paragraph_document(vec![
        styled_run("one", false, true),
        styled_run("two", true, false),
        styled_run("three", true, true),
    ]);
    let written = write_markdown(&document).expect("write adjacent styles");
    assert!(written.diagnostics.is_empty());
    assert_eq!(
        read_markdown(&written.markdown)
            .expect("re-read adjacent styles")
            .document,
        document,
        "serialized as {:?}",
        written.markdown
    );

    let boundary_whitespace = paragraph_document(vec![styled_run(" bold ", true, false)]);
    let normalized = write_markdown(&boundary_whitespace).expect("normalize boundary spaces");
    assert_eq!(normalized.markdown, "&#32;**bold**&#32;\n");
    assert!(normalized
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.construct == "styled boundary whitespace"));
}

const BOUNDARY_PUNCTUATION: &str = "styled boundary punctuation";

fn assert_boundary_punctuation_case(
    document: Document,
    expected_markdown: &str,
    expected_words: StyledWords,
    diagnosed: bool,
) {
    let written = write_markdown(&document).expect("write");
    assert_eq!(written.markdown, expected_markdown);
    let reported = written
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.construct == BOUNDARY_PUNCTUATION)
        .collect::<Vec<_>>();
    assert_eq!(reported.len(), usize::from(diagnosed), "{reported:?}");
    for diagnostic in reported {
        assert_eq!(diagnostic.action, DiagnosticAction::Normalized);
        assert_eq!(diagnostic.fidelity_impact, FidelityImpact::Minor);
    }
    assert_eq!(
        reread_words(&document),
        expected_words,
        "serialized as {:?}",
        written.markdown
    );
}

#[test]
fn issue_583_cjk_labels_and_brackets_keep_their_words_styled() {
    assert_boundary_punctuation_case(
        paragraph_document(vec![
            styled_run("注意：", true, false),
            plain_run("このファイルは削除されます。"),
        ]),
        "**注意**：このファイルは削除されます。\n",
        vec![
            word("注意", true, false),
            word("：このファイルは削除されます。", false, false),
        ],
        true,
    );
    assert_boundary_punctuation_case(
        paragraph_document(vec![
            styled_run("重要：", true, false),
            plain_run("请在周五前提交。"),
        ]),
        "**重要**：请在周五前提交。\n",
        vec![
            word("重要", true, false),
            word("：请在周五前提交。", false, false),
        ],
        true,
    );
    assert_boundary_punctuation_case(
        paragraph_document(vec![
            plain_run("价格"),
            styled_run("（含税）", true, false),
            plain_run("为100元"),
        ]),
        "价格（**含税**）为100元\n",
        vec![
            word("价格（", false, false),
            word("含税", true, false),
            word("）为100元", false, false),
        ],
        true,
    );
    assert_boundary_punctuation_case(
        paragraph_document(vec![styled_run("完了。", true, false), plain_run("次")]),
        "**完了**。次\n",
        vec![word("完了", true, false), word("。次", false, false)],
        true,
    );
}

#[test]
fn issue_1741_whitespace_exposed_by_the_peel_moves_outside_the_delimiters() {
    assert_boundary_punctuation_case(
        paragraph_document(vec![
            styled_run("Revenue (", true, false),
            plain_run("USD)"),
        ]),
        "**Revenue** (USD)\n",
        vec![word("Revenue", true, false), word(" (USD)", false, false)],
        true,
    );
    assert_boundary_punctuation_case(
        paragraph_document(vec![
            plain_run("Cost"),
            styled_run("$ 5 total", true, false),
        ]),
        "Cost\\$ **5 total**\n",
        vec![word("Cost$ ", false, false), word("5 total", true, false)],
        true,
    );
    assert_boundary_punctuation_case(
        paragraph_document(vec![
            plain_run("a"),
            styled_run("( )", false, true),
            plain_run("b"),
        ]),
        "a( )b\n",
        vec![word("a( )b", false, false)],
        true,
    );
    assert_boundary_punctuation_case(
        table_document(vec![plain_run("Cost"), styled_run("$ 5", true, true)]),
        "| Cost\\$ ***5*** |\n| --- |\n| c |\n",
        vec![word("Cost$ ", false, false), word("5", true, true)],
        true,
    );
}

#[test]
fn issue_583_ascii_punctuation_next_to_letters_keeps_its_words_styled() {
    assert_boundary_punctuation_case(
        paragraph_document(vec![styled_run("C#", true, false), plain_run("code")]),
        "**C**\\#code\n",
        vec![word("C", true, false), word("#code", false, false)],
        true,
    );
    assert_boundary_punctuation_case(
        paragraph_document(vec![plain_run("see"), styled_run("(below)", false, true)]),
        "see(*below)*\n",
        vec![word("see(", false, false), word("below)", false, true)],
        true,
    );
    assert_boundary_punctuation_case(
        paragraph_document(vec![
            styled_run("foo", true, false),
            styled_run("(bar)", false, true),
        ]),
        "**foo**(*bar)*\n",
        vec![
            word("foo", true, false),
            word("(", false, false),
            word("bar)", false, true),
        ],
        true,
    );
}

#[test]
fn issue_583_bold_italic_link_and_table_cell_runs_are_handled() {
    assert_boundary_punctuation_case(
        paragraph_document(vec![styled_run("注意：", true, true), plain_run("本文")]),
        "***注意***：本文\n",
        vec![word("注意", true, true), word("：本文", false, false)],
        true,
    );
    assert_boundary_punctuation_case(
        table_document(vec![styled_run("C#", true, false), plain_run("code")]),
        "| **C**\\#code |\n| --- |\n| c |\n",
        vec![word("C", true, false), word("#code", false, false)],
        true,
    );
    assert_boundary_punctuation_case(
        paragraph_document(vec![
            Run {
                link: Some(Link {
                    target: "https://example.com/".into(),
                    title: None,
                }),
                ..styled_run("注意：", true, false)
            },
            plain_run("本文"),
        ]),
        "[**注意：**](<https://example.com/>)本文\n",
        vec![word("注意：", true, false), word("本文", false, false)],
        false,
    );
}

#[test]
fn issue_583_all_punctuation_runs_are_emitted_unstyled_with_a_diagnostic() {
    assert_boundary_punctuation_case(
        paragraph_document(vec![
            plain_run("注意"),
            styled_run("：", true, false),
            plain_run("本文"),
        ]),
        "注意：本文\n",
        vec![word("注意：本文", false, false)],
        true,
    );
}

#[test]
fn issue_583_flanking_delimiters_are_left_byte_identical() {
    assert_boundary_punctuation_case(
        paragraph_document(vec![
            styled_run("Note:", true, false),
            plain_run(" the file is removed."),
        ]),
        "**Note:** the file is removed.\n",
        vec![
            word("Note:", true, false),
            word(" the file is removed.", false, false),
        ],
        false,
    );
    assert_boundary_punctuation_case(
        paragraph_document(vec![
            styled_run("foo", true, false),
            styled_run("bar", false, true),
        ]),
        "**foo***bar*\n",
        vec![word("foo", true, false), word("bar", false, true)],
        false,
    );
    assert_boundary_punctuation_case(
        paragraph_document(vec![styled_run("（含税）", true, false)]),
        "**（含税）**\n",
        vec![word("（含税）", true, false)],
        false,
    );
    assert_boundary_punctuation_case(
        paragraph_document(vec![
            plain_run("price "),
            styled_run("(net)", true, false),
            plain_run(" total"),
        ]),
        "price **(net)** total\n",
        vec![
            word("price ", false, false),
            word("(net)", true, false),
            word(" total", false, false),
        ],
        false,
    );
}
