use super::docx_import_support::{
    body_document, diagnostic_constructs, document_parts, fixture, paragraph_texts, Parts, HEADER,
    WORD_CHARACTERS,
};
use crate::common::{to_markdown, to_plain_text};
use iqleb_core::inspect;
use iqleb_core::rich_content::read_docx;
use iqleb_core::rich_content::DiagnosticAction;
use iqleb_core::rich_content::Document;
use iqleb_core::rich_content::DocumentBlock;
use iqleb_core::rich_content::FidelityImpact;
use std::fs::{self};

#[test]
fn raw_line_endings_inside_text_read_as_one_space() {
    let body = "<w:p><w:r><w:t xml:space=\"preserve\">line one\nline two\r\nline three\rline four</w:t></w:r></w:p>\
        <w:p><w:r><w:t>Dear\n  customer,\n  thanks.</w:t></w:r></w:p>\
        <w:p><w:r><w:t>kept</w:t><w:br/><w:t>hard\r\nbreak</w:t><w:cr/><w:t>after</w:t></w:r></w:p>\
        <w:tbl><w:tr><w:tc><w:p><w:r><w:t>cell\none</w:t></w:r></w:p></w:tc></w:tr></w:tbl>\
        <w:p><w:hyperlink w:anchor=\"a\"><w:r><w:t>link\r\ntext</w:t></w:r></w:hyperlink></w:p>";
    let (temp, path) = fixture(&document_parts(&body_document(body)));
    let report = read_docx(&path).expect("DOCX imports");
    assert_eq!(
        paragraph_texts(&report.document),
        [
            "line one line two line three line four",
            "Dear   customer,   thanks.",
            "kept\nhard break\nafter",
            "link text",
        ]
    );

    let text = temp.path().join("raw.txt");
    to_plain_text(&path, &text).expect("DOCX plain-text conversion");
    let text = fs::read_to_string(&text).expect("plain-text output");
    assert!(
        text.contains("line one line two line three line four\n"),
        "{text:?}"
    );
    assert!(text.contains("cell one"), "{text:?}");

    let markdown = temp.path().join("raw.md");
    to_markdown(&path, &markdown).expect("DOCX Markdown conversion");
    let markdown = fs::read_to_string(&markdown).expect("Markdown output");
    assert!(
        markdown.contains("line one line two line three line four\n"),
        "{markdown:?}"
    );
    assert!(markdown.contains("kept\\\nhard break"), "{markdown:?}");
}

#[test]
fn word_character_elements_keep_their_text() {
    let (temp, path) = fixture(&document_parts(WORD_CHARACTERS));
    let report = read_docx(&path).expect("Word-shaped DOCX imports");
    assert_eq!(
        paragraph_texts(&report.document),
        [
            "Call 555\u{2011}1234 for details.",
            "Status: \u{2713} approved. Step 1 \u{1F86A} Step 2 \u{1F60A}",
            "Call Iqleb on 555\u{2011}1234",
            "Done \u{2713} and cooperate\nnext line",
            "Ratio \u{3B1} \u{2265} 2",
        ]
    );

    let text = temp.path().join("word.txt");
    to_plain_text(&path, &text).expect("DOCX plain-text conversion");
    assert_eq!(
        fs::read_to_string(&text).expect("plain-text output"),
        "Call 555\u{2011}1234 for details.\n\n\
         Status: \u{2713} approved. Step 1 \u{1F86A} Step 2 \u{1F60A}\n\n\
         Call Iqleb on 555\u{2011}1234\n\n\
         Done \u{2713} and cooperate\nnext line\n\n\
         Ratio \u{3B1} \u{2265} 2\n"
    );

    let markdown = temp.path().join("word.md");
    to_markdown(&path, &markdown).expect("DOCX Markdown conversion");
    let markdown = fs::read_to_string(&markdown).expect("Markdown output");
    for expected in [
        "Call 555\u{2011}1234 for details.\n\n",
        "Status: \u{2713} approved. Step 1 \u{1F86A} Step 2 \u{1F60A}\n\n",
        "Done \u{2713} and cooperate\\\nnext line\n\n",
    ] {
        assert!(
            markdown.contains(expected),
            "expected {expected:?} in:\n{markdown}"
        );
    }
}

#[test]
fn word_markers_and_kept_characters_produce_no_warnings() {
    let (_temp, path) = fixture(&document_parts(WORD_CHARACTERS));
    let report = read_docx(&path).expect("Word-shaped DOCX imports");
    assert_eq!(diagnostic_constructs(&report.document), Vec::<&str>::new());

    let inspection = inspect(&path, None)
        .expect("Word-shaped DOCX inspection")
        .document
        .expect("document inspection payload");
    assert!(
        inspection.diagnostics.is_empty(),
        "{:?}",
        inspection.diagnostics
    );
    assert!(inspection
        .text_preview
        .starts_with("Call 555\u{2011}1234 for details."));
}

#[test]
fn long_word_documents_full_of_markers_still_import() {
    let body = (0..600)
        .map(|line| {
            format!(
                r#"<w:p><w:proofErr w:type="spellStart"/><w:r><w:lastRenderedPageBreak/><w:t>Line {line}</w:t></w:r><w:proofErr w:type="spellEnd"/></w:p>"#
            )
        })
        .collect::<String>();
    let (_temp, path) = fixture(&document_parts(&body_document(&body)));
    let report = read_docx(&path).expect("1,800 content-free markers must not refuse the import");
    assert_eq!(paragraph_texts(&report.document).len(), 600);
    assert_eq!(diagnostic_constructs(&report.document), Vec::<&str>::new());
}

#[test]
fn symbol_characters_map_to_unicode_or_name_their_font_and_code() {
    let body = r#"<w:p><w:r>
        <w:sym w:font="Wingdings" w:char="00FC"/>
        <w:sym w:font="Wingdings 2" w:char="F050"/>
        <w:sym w:font="Symbol" w:char="F080"/>
        <w:sym w:font="Symbol" w:char="F0A5"/>
        <w:sym w:font="Webdings&#x1B;" w:char="F021"/>
    </w:r></w:p>"#;
    let (_temp, path) = fixture(&document_parts(&body_document(body)));
    let report = read_docx(&path).expect("symbol DOCX imports");
    assert_eq!(paragraph_texts(&report.document), ["\u{2713}\u{221E}"]);
    let omitted = report
        .document
        .diagnostics
        .iter()
        .map(|diagnostic| {
            (
                diagnostic.construct.as_str(),
                diagnostic.action,
                diagnostic.fidelity_impact,
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        omitted,
        [
            (
                "sym: Symbol F080",
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent
            ),
            (
                "sym: Webdings F021",
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent
            ),
            (
                "sym: Wingdings 2 F050",
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent
            ),
        ]
    );
}

#[test]
fn symbols_in_ordinary_unicode_fonts_keep_their_code_point() {
    let body = r#"<w:p><w:r>
        <w:sym w:font="MS Gothic" w:char="2610"/><w:t> a</w:t>
        <w:sym w:font="MS Gothic" w:char="2612"/><w:t> b</w:t>
        <w:sym w:font="Segoe UI Symbol" w:char="2192"/>
        <w:sym w:font="Arial" w:char="00A9"/>
        <w:sym w:font="Wingdings" w:char="2713"/>
        <w:sym w:font="Webdings" w:char="2611"/>
    </w:r></w:p>"#;
    let (_temp, path) = fixture(&document_parts(&body_document(body)));
    let report = read_docx(&path).expect("Unicode symbol DOCX imports");
    assert_eq!(
        paragraph_texts(&report.document),
        ["\u{2610} a\u{2612} b\u{2192}\u{a9}\u{2713}\u{2611}"]
    );
    assert!(report.document.diagnostics.is_empty());
}

#[test]
fn unmappable_symbols_are_omitted_with_a_precise_note() {
    let body = r#"<w:p><w:r><w:t>x</w:t>
        <w:sym w:font="Arial" w:char="F0FC"/>
        <w:sym w:font="MS Gothic" w:char="D800"/>
        <w:sym w:font="MS Gothic" w:char="FFFF"/>
        <w:sym w:font="MS Gothic" w:char="0007"/>
        <w:sym w:font="MS Gothic" w:char="zz"/>
        <w:sym w:font="MS Gothic"/>
    </w:r></w:p>"#;
    let (_temp, path) = fixture(&document_parts(&body_document(body)));
    let report = read_docx(&path).expect("unmappable symbol DOCX imports");
    assert_eq!(paragraph_texts(&report.document), ["x"]);
    assert_eq!(report.document.diagnostics.len(), 6);
    assert!(report
        .document
        .diagnostics
        .iter()
        .all(|diagnostic| !diagnostic.message.contains("no known Unicode equivalent")));
}

#[test]
fn alternate_content_reads_its_fallback_and_warns_when_nothing_readable_remains() {
    let body = r#"<w:p>
        <w:r><w:t xml:space="preserve">Before </w:t></w:r>
        <w:r><mc:AlternateContent><mc:Choice Requires="w16se"><w16se:symEx w16se:font="Segoe UI Emoji" w16se:char="1F44D"/></mc:Choice><mc:Fallback><w:t>&#x1F44D;</w:t></mc:Fallback></mc:AlternateContent></w:r>
        <w:r><mc:AlternateContent><mc:Choice Requires="wps"><w:drawing/></mc:Choice><mc:Fallback><w:pict><v:rect/></w:pict></mc:Fallback></mc:AlternateContent></w:r>
        <w:r><mc:AlternateContent><mc:Choice Requires="w16se"><w16se:symEx w16se:font="Segoe UI Emoji" w16se:char="1F44E"/></mc:Choice></mc:AlternateContent><w:t xml:space="preserve"> after</w:t></w:r>
    </w:p>"#;
    let (_temp, path) = fixture(&document_parts(&body_document(body)));
    let report = read_docx(&path).expect("alternate-content DOCX imports");
    assert_eq!(
        paragraph_texts(&report.document),
        ["Before \u{1F44D} after"]
    );
    assert_eq!(
        diagnostic_constructs(&report.document),
        ["AlternateContent", "pict"]
    );
}

const HIDDEN_TEXT_BODY: &str = r#"
<w:p><w:r><w:t xml:space="preserve">Question 1: What is 7 x 6? </w:t></w:r><w:r><w:rPr><w:vanish/></w:rPr><w:t>Answer: 42</w:t></w:r><w:r><w:rPr><w:vanish w:val="1"/></w:rPr><w:t>Hint</w:t></w:r></w:p>
<w:p><w:r><w:rPr><w:vanish w:val="0"/></w:rPr><w:t xml:space="preserve">Shown zero. </w:t></w:r><w:r><w:rPr><w:vanish w:val="false"/></w:rPr><w:t>Shown false.</w:t></w:r></w:p>
<w:p><w:hyperlink w:anchor="top"><w:r><w:rPr><w:vanish/></w:rPr><w:t>Hidden link</w:t></w:r></w:hyperlink><w:r><w:t>Visible tail</w:t></w:r></w:p>
"#;

#[test]
fn hidden_runs_are_omitted_with_one_diagnostic_and_vanish_off_stays_visible() {
    let (temp, path) = fixture(&document_parts(&body_document(HIDDEN_TEXT_BODY)));
    let report = read_docx(&path).expect("hidden text imports");
    assert_eq!(
        paragraph_texts(&report.document),
        [
            "Question 1: What is 7 x 6? ",
            "Shown zero. Shown false.",
            "Visible tail",
        ]
    );
    assert_eq!(diagnostic_constructs(&report.document), ["hidden text"]);

    let text_path = temp.path().join("hidden.txt");
    to_plain_text(&path, &text_path).expect("plain-text conversion");
    let text = fs::read_to_string(text_path).expect("plain text");
    assert!(!text.contains("Answer: 42"));
    assert!(!text.contains("Hint"));
    assert!(text.contains("Shown zero. Shown false."));

    let markdown_path = temp.path().join("hidden.md");
    to_markdown(&path, &markdown_path).expect("Markdown conversion");
    let markdown = fs::read_to_string(markdown_path).expect("Markdown");
    assert!(!markdown.contains("Answer: 42"));
}

#[test]
fn malformed_run_color_never_panics_the_parser() {
    for (color, expected) in [
        ("FF0000", Some(0xFF)),
        ("#FF0000", Some(0xFF)),
        ("GG0000", None),
        ("auto", None),
        ("0é000", None),
        ("0🙂0", None),
    ] {
        let body = format!(
            "<w:p><w:r><w:rPr><w:color w:val=\"{color}\"/></w:rPr><w:t>safe text</w:t></w:r></w:p>"
        );
        let (_dir, path) = fixture(&document_parts(&body_document(&body)));
        let document = read_docx(&path)
            .unwrap_or_else(|error| panic!("color {color:?} refused: {}", error.kind()))
            .document;
        assert_eq!(paragraph_texts(&document), ["safe text"], "color {color:?}");
        let parsed = document.sections[0]
            .blocks
            .iter()
            .find_map(|block| match block {
                DocumentBlock::Paragraph(paragraph) => paragraph.runs[0].style.color,
                _ => None,
            })
            .map(|color| color.red);
        assert_eq!(parsed, expected, "color {color:?}");
    }
}

#[test]
fn crlf_split_across_styled_runs_reads_as_two_spaces_not_a_break() {
    let body = "<w:p><w:r><w:t>first&#13;</w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>&#10;second</w:t></w:r></w:p>";
    let (_dir, path) = fixture(&document_parts(&body_document(body)));
    let document = read_docx(&path).unwrap().document;
    assert_eq!(paragraph_texts(&document), ["first  second"]);
    let direct = iqleb_core::rich_content::write_plain_text(&document).unwrap();
    assert_eq!(direct.text, "first  second\n");
}

fn ruby_run(base: &str, guide: &str) -> String {
    format!(
        r#"<w:r><w:ruby><w:rubyPr><w:rubyAlign w:val="distributeSpace"/><w:hps w:val="10"/><w:hpsRaise w:val="18"/><w:hpsBaseText w:val="21"/><w:lid w:val="ja-JP"/></w:rubyPr><w:rt><w:r><w:t>{guide}</w:t></w:r></w:rt><w:rubyBase><w:r><w:t>{base}</w:t></w:r></w:rubyBase></w:ruby></w:r>"#
    )
}

fn plain_run(text: &str) -> String {
    format!("<w:r><w:t>{text}</w:t></w:r>")
}

fn ruby_sentence() -> String {
    format!(
        "<w:p>{}{}{}{}{}</w:p>",
        plain_run("私は"),
        ruby_run("東京", "とうきょう"),
        plain_run("に"),
        ruby_run("行", "い"),
        plain_run("きます。")
    )
}

fn ruby_warnings(document: &Document) -> Vec<(&str, &str)> {
    document
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.construct == "ruby")
        .map(|diagnostic| {
            (
                diagnostic
                    .location
                    .package_part
                    .as_deref()
                    .unwrap_or_default(),
                diagnostic.message.as_str(),
            )
        })
        .collect()
}

#[test]
fn ruby_base_text_is_read_in_place_and_the_phonetic_guide_is_omitted() {
    let (temp, path) = fixture(&document_parts(&body_document(&ruby_sentence())));
    let report = read_docx(&path).expect("ruby imports");
    assert_eq!(paragraph_texts(&report.document), ["私は東京に行きます。"]);
    assert_eq!(
        ruby_warnings(&report.document),
        [(
            "word/document.xml",
            "The phonetic guide text of a ruby annotation was omitted; its base text was kept."
        )]
    );

    let text_path = temp.path().join("ruby.txt");
    to_plain_text(&path, &text_path).expect("plain-text conversion");
    assert!(fs::read_to_string(text_path)
        .expect("plain text")
        .starts_with("私は東京に行きます。\n"));
    let markdown_path = temp.path().join("ruby.md");
    to_markdown(&path, &markdown_path).expect("Markdown conversion");
    assert!(fs::read_to_string(markdown_path)
        .expect("Markdown")
        .starts_with("私は東京に行きます。\n"));
}

#[test]
fn ruby_base_content_reads_like_the_same_runs_outside_ruby() {
    let body = concat!(
        r#"<w:p><w:hyperlink w:anchor="top"><w:r><w:ruby><w:rt><w:r><w:t>とう</w:t></w:r><w:r><w:t>きょう</w:t></w:r></w:rt><w:rubyBase>"#,
        r#"<w:r><w:rPr><w:b/></w:rPr><w:t>東</w:t></w:r><w:r><w:tab/><w:t>京</w:t><w:br/><w:t>都</w:t></w:r>"#,
        r#"<w:ins w:id="1" w:author="A"><w:r><w:t>府</w:t></w:r></w:ins>"#,
        r#"</w:rubyBase></w:ruby></w:r></w:hyperlink></w:p>"#,
    );
    let (_temp, path) = fixture(&document_parts(&body_document(body)));
    let report = read_docx(&path).expect("ruby imports");
    assert_eq!(paragraph_texts(&report.document), ["東\t京\n都府"]);
    let DocumentBlock::Paragraph(paragraph) = &report.document.sections[0].blocks[0] else {
        panic!("paragraph");
    };
    assert!(paragraph.runs[0].style.bold);
    assert!(!paragraph.runs[1].style.bold);
    assert!(paragraph.runs.iter().all(|run| run.link.is_some()));
}

#[test]
fn ruby_in_cells_headers_and_odd_shapes_neither_panics_nor_changes_the_text() {
    let nested = format!(
        "<w:r><w:ruby><w:rt><w:r><w:t>x</w:t></w:r></w:rt><w:rubyBase>{}</w:rubyBase></w:ruby></w:r>",
        ruby_run("内", "うち")
    );
    let body = [
        format!(
            "<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"1\"/></w:tblGrid><w:tr><w:tc><w:p>{}</w:p></w:tc></w:tr></w:tbl>",
            ruby_run("表", "ひょう")
        ),
        "<w:p><w:r><w:ruby><w:rt><w:r><w:t>g</w:t></w:r></w:rt></w:ruby></w:r></w:p>".to_owned(),
        "<w:p><w:r><w:ruby><w:rubyBase><w:r><w:t>base</w:t></w:r></w:rubyBase></w:ruby></w:r></w:p>".to_owned(),
        "<w:p><w:r><w:ruby><w:rt/><w:rubyBase><w:r><w:t>a</w:t></w:r></w:rubyBase><w:rubyBase><w:r><w:t>b</w:t></w:r></w:rubyBase></w:ruby></w:r></w:p>".to_owned(),
        format!("<w:p>{nested}</w:p>"),
        "<w:p><w:r><w:t>before</w:t><w:ruby><w:rt/><w:rubyBase><w:r><w:t>mid</w:t></w:r></w:rubyBase></w:ruby><w:t>after</w:t></w:r></w:p>".to_owned(),
    ]
    .concat();
    let parts = Parts {
        header: HEADER.replace(
            "<w:r><w:t>Representative header</w:t></w:r>",
            &ruby_run("頭", "あたま"),
        ),
        ..document_parts(
            &body_document(&body)
                .replace(
                    "<w:sectPr/>",
                    r#"<w:sectPr><w:headerReference w:type="default" r:id="rHeader"/></w:sectPr>"#,
                )
                .replace(
                    "<w:document ",
                    r#"<w:document xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
                ),
        )
    };
    let (_temp, path) = fixture(&parts);
    let report = read_docx(&path).expect("odd ruby imports");
    assert_eq!(
        paragraph_texts(&report.document),
        ["", "base", "ab", "内", "beforemidafter"]
    );
    assert_eq!(
        ruby_warnings(&report.document)
            .iter()
            .map(|(part, _)| *part)
            .collect::<Vec<_>>(),
        ["word/document.xml", "word/header1.xml"]
    );
    let preview = inspect(&path, None)
        .expect("DOCX inspection")
        .document
        .expect("document inspection payload")
        .text_preview;
    assert!(preview.starts_with("表"), "{preview}");
    assert!(preview.contains("頭"), "{preview}");
}

const BIDI_WRAPPED_BODY: &str = r#"<w:p><w:r><w:t xml:space="preserve">override: </w:t></w:r><w:bdo w:val="rtl"><w:r><w:t>insidebdo</w:t></w:r></w:bdo><w:r><w:t xml:space="preserve"> after</w:t></w:r></w:p>
<w:p><w:dir w:val="rtl"><w:r><w:t>insidedir</w:t></w:r></w:dir></w:p>
<w:p><w:dir w:val="ltr"><w:bdo w:val="rtl"><w:r><w:t>nested</w:t></w:r></w:bdo></w:dir></w:p>
<w:p><w:ins w:id="1" w:author="A"><w:smartTag w:uri="u" w:element="e"><w:bdo w:val="ltr"><w:r><w:t>deep</w:t></w:r></w:bdo></w:smartTag></w:ins></w:p>
<w:p><w:hyperlink w:anchor="top"><w:bdo w:val="rtl"><w:r><w:t>inlink</w:t></w:r></w:bdo></w:hyperlink></w:p>
<w:p><w:dir w:val="rtl"/><w:bdo/><w:r><w:t>emptywrappers</w:t></w:r></w:p>
<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="1"/></w:tblGrid><w:tr><w:tc><w:p><w:dir w:val="rtl"><w:r><w:t>incell</w:t></w:r></w:dir></w:p></w:tc></w:tr></w:tbl>
"#;

#[test]
fn bidirectional_wrappers_keep_their_text_everywhere() {
    let (temp, path) = fixture(&document_parts(&body_document(BIDI_WRAPPED_BODY)));
    let report = read_docx(&path).expect("bidirectional wrappers import");
    assert_eq!(
        paragraph_texts(&report.document),
        [
            "override: insidebdo after",
            "insidedir",
            "nested",
            "deep",
            "inlink",
            "emptywrappers",
        ]
    );
    let constructs = diagnostic_constructs(&report.document);
    assert!(
        constructs.contains(&"bidirectional override"),
        "{constructs:?}"
    );
    assert!(
        !constructs.iter().any(|name| matches!(*name, "bdo" | "dir")),
        "{constructs:?}"
    );

    let text_path = temp.path().join("bidi.txt");
    to_plain_text(&path, &text_path).expect("plain-text conversion");
    let text = fs::read_to_string(text_path).expect("plain text");
    for expected in [
        "insidebdo",
        "insidedir",
        "nested",
        "deep",
        "inlink",
        "incell",
    ] {
        assert!(text.contains(expected), "{expected:?} missing from {text}");
    }

    let markdown_path = temp.path().join("bidi.md");
    to_markdown(&path, &markdown_path).expect("Markdown conversion");
    let markdown = fs::read_to_string(markdown_path).expect("Markdown");
    for expected in ["insidebdo", "insidedir", "inlink", "incell"] {
        assert!(
            markdown.contains(expected),
            "{expected:?} missing from {markdown}"
        );
    }
}

#[test]
fn bidirectional_wrappers_keep_header_text() {
    let parts = Parts {
        header: HEADER.replace(
            "<w:r>",
            r#"<w:bdo w:val="rtl"><w:r><w:t>inheader</w:t></w:r></w:bdo><w:r>"#,
        ),
        ..Parts::default()
    };
    let (_temp, path) = fixture(&parts);
    let report = read_docx(&path).expect("bidirectional header imports");
    assert!(report.document.header_footers.iter().any(|(_, part)| {
        part.paragraphs[0]
            .runs
            .iter()
            .any(|run| run.text == "inheader")
    }));
}

#[test]
fn deeply_nested_bidirectional_wrappers_follow_the_smart_tag_depth_rule() {
    let nest = |tag: &str| {
        let open = format!("<w:{tag}>").repeat(500);
        let close = format!("</w:{tag}>").repeat(500);
        let body = format!("<w:p>{open}<w:r><w:t>x</w:t></w:r>{close}</w:p>");
        let (_temp, path) = fixture(&document_parts(&body_document(&body)));
        read_docx(&path).map(|_| ()).map_err(|error| {
            error
                .to_string()
                .split_once(" cannot be")
                .map(|rest| rest.1.to_owned())
        })
    };
    assert_eq!(nest("bdo"), nest("smartTag"));
    assert_eq!(nest("dir"), nest("smartTag"));
}
