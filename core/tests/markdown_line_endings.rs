use iqleb_core::rich_content::{
    read_markdown, write_markdown, Document, DocumentBlock, DocumentSection, Link, Paragraph, Run,
};

use super::markdown_support::{
    blocks, heading_document, paragraph, paragraph_document, paragraph_text, plain_run, styled_run,
    table_document,
};

fn linked_run(text: &str, bold: bool, italic: bool, link: Option<&str>) -> Run {
    Run {
        link: link.map(|target| Link {
            target: target.into(),
            title: None,
        }),
        ..styled_run(text, bold, italic)
    }
}

fn split_runs(first: &str, second: &str, bold: bool, italic: bool, link: Option<&str>) -> Vec<Run> {
    vec![
        linked_run(first, false, false, None),
        linked_run(second, bold, italic, link),
    ]
}

#[test]
fn crlf_split_across_styled_runs_matches_a_single_line_ending_in_every_context() {
    let styles = [
        (true, false, None),
        (false, true, None),
        (true, true, None),
        (false, false, Some("https://example.com/")),
        (true, false, Some("https://example.com/")),
    ];
    let contexts: [fn(Vec<Run>) -> Document; 3] =
        [paragraph_document, table_document, heading_document];
    for (bold, italic, link) in styles {
        for build in contexts {
            let crlf = write_markdown(&build(split_runs(
                "first\r", "\nsecond", bold, italic, link,
            )))
            .expect("crlf");
            for (first, second) in [
                ("first\r\n", "second"),
                ("first\r", "second"),
                ("first\n", "second"),
            ] {
                let single = write_markdown(&build(split_runs(first, second, bold, italic, link)))
                    .expect("single");
                assert_eq!(
                    crlf.markdown, single.markdown,
                    "{bold} {italic} {link:?} {first:?} {second:?}"
                );
            }
        }
    }
}

#[test]
fn crlf_split_across_bold_runs_yields_one_hard_break_and_keeps_bold() {
    let document = paragraph_document(split_runs("first\r", "\nsecond", true, false, None));
    let written = write_markdown(&document).expect("write");
    assert_eq!(written.markdown, "first\\\n**second**\n");
    let reread = read_markdown(&written.markdown).expect("re-read");
    match &blocks(&reread.document)[0] {
        DocumentBlock::Paragraph(paragraph) => {
            assert_eq!(paragraph_text(paragraph), "first\nsecond");
            assert!(paragraph.runs.last().expect("run").style.bold);
        }
        other => panic!("unexpected block {other:?}"),
    }
}

#[test]
fn crlf_split_around_an_empty_run_is_one_line_ending() {
    let runs = vec![
        linked_run("a\r", false, false, None),
        linked_run("", true, false, None),
        linked_run("\nb", false, true, None),
    ];
    let written = write_markdown(&paragraph_document(runs)).expect("write");
    assert_eq!(written.markdown, "a\\\n*b*\n");
}

#[test]
fn crlf_split_into_a_lone_line_feed_run_keeps_the_following_line_feed() {
    let runs = vec![
        linked_run("a\r", false, false, None),
        linked_run("\n", true, false, None),
        linked_run("\nb", false, true, None),
    ];
    let written = write_markdown(&paragraph_document(runs)).expect("write");
    assert_eq!(written.markdown, "a\\\n\\\n*b*\n");
}

#[test]
fn trailing_break_runs_of_any_style_are_dropped_and_ordered_markers_end_the_line() {
    let document = Document {
        sections: vec![DocumentSection {
            blocks: vec![
                DocumentBlock::Paragraph(Paragraph {
                    runs: vec![plain_run("Note\r\n"), styled_run("\n", true, false)],
                    ..Paragraph::default()
                }),
                DocumentBlock::Paragraph(paragraph("7)")),
                DocumentBlock::Paragraph(paragraph("a\n 12.")),
                DocumentBlock::Paragraph(paragraph("a\n  ==")),
            ],
            ..DocumentSection::default()
        }],
        ..Document::default()
    };

    let written = write_markdown(&document).expect("serialize trailing breaks");

    assert_eq!(
        written.markdown,
        "Note\n\n7\\)\n\na\\\n&#32;12\\.\n\na\\\n&#32; \\==\n"
    );
}

#[test]
fn br_tags_read_as_hard_breaks_in_paragraphs_and_table_cells() {
    for tag in ["<br>", "<br/>", "<br />", "<BR>"] {
        let source = format!("First line{tag}second line\n\n| Item | Note |\n| --- | --- |\n| Tea | hot{tag}sweet |\n");
        let report = read_markdown(&source).expect("br reads");
        let DocumentBlock::Paragraph(paragraph) = &blocks(&report.document)[0] else {
            panic!("paragraph");
        };
        assert_eq!(
            paragraph_text(paragraph),
            "First line\nsecond line",
            "{tag}"
        );
        let DocumentBlock::Table(table) = &blocks(&report.document)[1] else {
            panic!("table");
        };
        assert_eq!(
            paragraph_text(&table.rows[1].cells[1].paragraphs[0]),
            "hot\nsweet",
            "{tag}"
        );
        assert!(
            !report
                .document
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.construct == "raw HTML"),
            "{tag}"
        );
    }
}

const LINE_ENDING_CASES: [&str; 15] = [
    "Intro\n\n```\ncode line one\n  code line two\n```\n\nMiddle\n\n~~~\n<tag> in tilde fence\n~~~\n\nOutro\n",
    "A\n\n~~~\nx\n~~~\n\nB\n\nC\n",
    "```\n\nB\n",
    "~~~\ncode\n~~~\n\nB\n",
    "    ind\nbar\n",
    "    ind\n\nB\n",
    "> a\n> b\n\nB\n",
    "<div>\nx\n</div>\n\ny\n",
    "---\ntitle: My Doc\n---\n\n# Intro\n\nBody.\n",
    "+++\ntitle = \"x\"\n+++\n\nBody\n",
    "# Title ##\n\nSetext\n===\n\n[ref]: http://example.com\n\n[ref] link\n",
    "| a | b |\n|---|---|\n| 1 | 2 |\n\nhard  \nbreak\\\nnext\n",
    "Note[^1]\n\n[^1]: footnote\n    second line\n\n- one\n- two\n\n1. a\n2. b\n",
    "```rust\nfn main() {}\n```\nlast line without ending",
    "text\n\n```\ncode\n```\n",
];

const LONE_CR_ONLY_CASES: [&str; 1] = ["`code\nspan` and ``a\nb``\n\n    tail\n"];

fn with_line_ending(source: &str, ending: &str) -> String {
    const MIXED: [&str; 3] = ["\r", "\r\n", "\n"];
    let mut line = 0;
    let mut out = String::new();
    for part in source.split_inclusive('\n') {
        match part.strip_suffix('\n') {
            Some(content) => {
                out.push_str(content);
                out.push_str(if ending == "mixed" {
                    MIXED[line % 3]
                } else {
                    ending
                });
                line += 1;
            }
            None => out.push_str(part),
        }
    }
    out
}

fn document_sections(source: &str) -> String {
    format!(
        "{:?}",
        read_markdown(source).expect("reads").document.sections
    )
}

#[test]
fn issue_2263_every_line_ending_reads_the_same() {
    for case in LINE_ENDING_CASES {
        for lf in [case, case.trim_end_matches('\n')] {
            let expected = document_sections(lf);
            for ending in ["\r", "\r\n", "mixed"] {
                assert_eq!(
                    document_sections(&with_line_ending(lf, ending)),
                    expected,
                    "{ending:?} {lf:?}"
                );
            }
        }
    }
}

#[test]
fn issue_2263_lone_carriage_returns_in_code_spans_read_like_line_feeds() {
    for case in LONE_CR_ONLY_CASES {
        assert_eq!(
            document_sections(&with_line_ending(case, "\r")),
            document_sections(case)
        );
    }
}

const CODE_SPAN_LINE_ENDING_CASES: [&str; 6] = [
    "``\nfoo\n``\n",
    "``\nfoo\nbar  \nbaz\n``\n",
    "``\nfoo \n``\n",
    "`foo   bar \nbaz`\n",
    "`code  \nspan`\n",
    "`code\\\nspan`\n",
];

#[test]
fn issue_2264_code_spans_over_crlf_read_like_line_feeds() {
    for case in CODE_SPAN_LINE_ENDING_CASES {
        for ending in ["\r\n", "\r"] {
            assert_eq!(
                document_sections(&with_line_ending(case, ending)),
                document_sections(case),
                "{ending:?} {case:?}"
            );
        }
    }
}
