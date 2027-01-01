use iqleb_core::rich_content::{
    read_markdown, write_docx, write_markdown, DiagnosticAction, DiagnosticCode, Document,
    DocumentBlock, DocumentSection, Link, Paragraph, Run,
};

use super::markdown_support::{
    assert_one_diagnostic_for, blocks, markdown_of, paragraph_text, styled_run,
};

#[test]
fn literal_url_entity_text_survives_markdown() {
    for target in [
        "https://example.com/?x=&copy;",
        "https://example.com/?x=&#65;",
        "https://example.com/?x=&#x41;",
        "https://example.com/?a=1&b=2",
    ] {
        let document = linked_document(&[target]);
        let written = write_markdown(&document).unwrap();
        let reread = read_markdown(&written.markdown).unwrap();
        let DocumentBlock::Paragraph(paragraph) = &blocks(&reread.document)[0] else {
            panic!("paragraph expected")
        };
        assert_eq!(paragraph.runs[0].link.as_ref().unwrap().target, target);
    }
}

const CASED_TARGETS: [&str; 4] = [
    "http://example.com/a",
    "HTTP://EXAMPLE.COM/A",
    "Https://example.com/a",
    "MAILTO:a@b.com",
];

const HOSTILE_CASED_TARGETS: [&str; 6] = [
    "HTTP://user:pw@example.com/",
    "HTTP:///x",
    "JAVASCRIPT:alert(1)",
    "DATA:text/html,x",
    "FILE:///etc/passwd",
    "VbScript:x",
];

fn linked_document(targets: &[&str]) -> Document {
    Document {
        sections: vec![DocumentSection {
            blocks: targets
                .iter()
                .enumerate()
                .map(|(index, target)| {
                    DocumentBlock::Paragraph(Paragraph {
                        runs: vec![Run {
                            text: format!("link{index}"),
                            link: Some(Link {
                                target: (*target).into(),
                                title: None,
                            }),
                            ..Run::default()
                        }],
                        ..Paragraph::default()
                    })
                })
                .collect(),
            ..DocumentSection::default()
        }],
        ..Document::default()
    }
}

#[test]
fn markdown_reader_keeps_links_whose_scheme_is_cased() {
    let source = CASED_TARGETS
        .iter()
        .enumerate()
        .map(|(index, target)| format!("[link{index}]({target})\n\n"))
        .collect::<String>();
    let report = read_markdown(&source).expect("links parse");
    let targets = blocks(&report.document)
        .iter()
        .map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => paragraph.runs[0]
                .link
                .as_ref()
                .map(|link| link.target.as_str()),
            _ => panic!("paragraph"),
        })
        .collect::<Vec<_>>();
    assert_eq!(targets, CASED_TARGETS.map(Some));
    assert!(report.document.diagnostics.is_empty());
}

#[test]
fn markdown_and_docx_writers_keep_links_whose_scheme_is_cased() {
    let document = linked_document(&CASED_TARGETS);
    let markdown = write_markdown(&document).expect("Markdown write");
    for target in CASED_TARGETS {
        assert!(
            markdown.markdown.contains(&format!("(<{target}>)")),
            "{target}: {}",
            markdown.markdown
        );
    }
    assert!(markdown.diagnostics.is_empty());
    let directory = tempfile::tempdir().expect("test output directory");
    write_docx(&document, &directory.path().join("cased.docx")).expect("DOCX write");
}

#[test]
fn hostile_cased_link_targets_stay_refused() {
    let source = HOSTILE_CASED_TARGETS
        .iter()
        .enumerate()
        .map(|(index, target)| format!("[link{index}](<{target}>)\n\n"))
        .collect::<String>();
    let report = read_markdown(&source).expect("links parse");
    assert!(blocks(&report.document).iter().all(|block| match block {
        DocumentBlock::Paragraph(paragraph) => paragraph.runs.iter().all(|run| run.link.is_none()),
        _ => false,
    }));
    let document = linked_document(&HOSTILE_CASED_TARGETS);
    let markdown = write_markdown(&document).expect("Markdown write");
    assert!(!markdown.markdown.contains("]("));
    for target in HOSTILE_CASED_TARGETS {
        let directory = tempfile::tempdir().expect("test output directory");
        let single = linked_document(&[target]);
        assert!(
            write_docx(&single, &directory.path().join("hostile.docx")).is_err(),
            "{target}"
        );
    }
}

#[test]
fn same_document_links_are_kept_and_not_reported_as_unsafe() {
    let report = read_markdown("[install](#install) [top](#top \"Top\")").expect("links parse");
    let DocumentBlock::Paragraph(paragraph) = &blocks(&report.document)[0] else {
        panic!("paragraph");
    };
    let targets: Vec<_> = paragraph
        .runs
        .iter()
        .filter_map(|run| run.link.as_ref())
        .map(|link| link.target.as_str())
        .collect();
    assert_eq!(targets, ["#install", "#top"]);
    assert!(report.document.diagnostics.is_empty());
}

#[test]
fn refused_fragments_keep_the_unsafe_diagnostic() {
    let report = read_markdown("[a](#) [b](<#two words>) [c](<#a#b>)").expect("links parse");
    assert_one_diagnostic_for(&report.document.diagnostics, "unsafe hyperlink target");
    let DocumentBlock::Paragraph(paragraph) = &blocks(&report.document)[0] else {
        panic!("paragraph");
    };
    assert!(paragraph.runs.iter().all(|run| run.link.is_none()));
}

#[test]
fn markdown_and_docx_writers_keep_a_same_document_link() {
    let document = linked_document(&["#_Toc1", "#na\u{ef}ve(1)&x"]);
    let written = write_markdown(&document).expect("Markdown write");
    assert!(written.diagnostics.is_empty(), "{:?}", written.diagnostics);
    assert!(written.markdown.contains("[link0](<#_Toc1>)"));
    assert!(written.markdown.contains("[link1](<#na\u{ef}ve(1)\\&x>)"));
    let directory = tempfile::tempdir().expect("test output directory");
    let output = directory.path().join("anchor.docx");
    write_docx(&document, &output).expect("DOCX write");
    let reread = iqleb_core::rich_content::read_docx(&output).expect("DOCX read");
    let DocumentBlock::Paragraph(paragraph) = &blocks(&reread.document)[1] else {
        panic!("paragraph");
    };
    assert_eq!(
        paragraph.runs[0]
            .link
            .as_ref()
            .map(|link| link.target.as_str()),
        Some("#na\u{ef}ve(1)&x")
    );
}

#[test]
fn an_over_long_fragment_stays_refused_in_both_writers() {
    let long = format!("#{}", "f".repeat(2_100));
    let document = linked_document(&[&long]);
    let markdown = write_markdown(&document).expect("Markdown write");
    assert!(!markdown.markdown.contains("]("));
    let directory = tempfile::tempdir().expect("test output directory");
    assert!(write_docx(&document, &directory.path().join("long.docx")).is_err());
    let report = read_markdown(&format!("[long](<{long}>)")).expect("link parses");
    assert_one_diagnostic_for(&report.document.diagnostics, "unsafe hyperlink target");
}

#[test]
fn the_docx_writer_refuses_a_fragment_with_whitespace_or_a_second_hash() {
    for target in ["#two words", "#a#b", "#"] {
        let directory = tempfile::tempdir().expect("test output directory");
        let document = linked_document(&[target]);
        assert!(
            write_docx(&document, &directory.path().join("bad.docx")).is_err(),
            "{target}"
        );
    }
}

#[test]
fn links_are_inert_and_unsafe_targets_keep_only_local_text() {
    let long = format!("https://example.com/{}", "a".repeat(2_100));
    let source = format!(
        "[web](https://example.com/x) [mail](mailto:a@example.com) [script](javascript:evil) [file](file:///tmp/a) [anchor](#local) [credentials](https://user@example.com/x) [mail-fragment](mailto:a@example.com#fragment) [mail-path](mailto:a@example.com/path) [long](<{long}>)"
    );
    let report = read_markdown(&source).expect("link syntax parses");
    let paragraph = match &blocks(&report.document)[0] {
        DocumentBlock::Paragraph(paragraph) => paragraph,
        _ => panic!("paragraph"),
    };
    assert_eq!(
        paragraph
            .runs
            .iter()
            .filter(|run| run.link.is_some())
            .count(),
        3
    );
    for text in [
        "script",
        "file",
        "credentials",
        "mail-fragment",
        "mail-path",
        "long",
    ] {
        assert!(
            paragraph_text(paragraph).contains(text)
                && !paragraph
                    .runs
                    .iter()
                    .any(|run| run.text.contains(text) && run.link.is_some()),
            "missing {text:?} in {paragraph:#?}"
        );
    }
    assert_eq!(
        report
            .document
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.construct == "unsafe hyperlink target")
            .count(),
        1
    );
    assert!(report.document.diagnostics.iter().all(|diagnostic| {
        diagnostic.code == DiagnosticCode::ExternalResource
            && diagnostic.action == DiagnosticAction::Omitted
    }));
}

#[test]
fn adjacent_runs_with_equal_link_share_one_link_and_different_links_stay_apart() {
    let link = |target: &str| Link {
        target: target.into(),
        title: None,
    };
    let linked = |text: &str, target: &str| Run {
        link: Some(link(target)),
        ..styled_run(text, true, false)
    };
    assert_eq!(
        markdown_of(vec![
            linked("docs", "https://example.com/a"),
            linked("site", "https://example.com/a"),
        ]),
        "[**docssite**](<https://example.com/a>)\n"
    );
    assert_eq!(
        markdown_of(vec![
            linked("one", "https://example.com/a"),
            linked("two", "https://example.com/b"),
        ]),
        "[**one**](<https://example.com/a>)[**two**](<https://example.com/b>)\n"
    );
}

#[test]
fn email_autolinks_become_mailto_links() {
    let report = read_markdown("Contact <alice@example.com> now.").expect("autolink reads");
    let DocumentBlock::Paragraph(paragraph) = &blocks(&report.document)[0] else {
        panic!("paragraph");
    };
    let link = paragraph
        .runs
        .iter()
        .find_map(|run| run.link.as_ref())
        .expect("link retained");
    assert_eq!(link.target, "mailto:alice@example.com");
    assert_eq!(paragraph_text(paragraph), "Contact alice@example.com now.");
    assert!(report.document.diagnostics.is_empty());
}
