use super::support::*;
use crate::common::options::options_for;
use crate::common::to_markdown;
use iqleb_core::OutputFormat;
use std::fs;

#[test]
fn a_bookmark_hyperlink_becomes_a_same_document_markdown_link_without_a_warning() {
    let parts = Parts {
        document: r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:p><w:r><w:t xml:space="preserve">See </w:t></w:r><w:hyperlink w:anchor="_Toc1" w:history="1"><w:r><w:t>Chapter 1</w:t></w:r></w:hyperlink></w:p>
    <w:p><w:bookmarkStart w:id="0" w:name="_Toc1"/><w:r><w:t>Chapter 1 text</w:t></w:r><w:bookmarkEnd w:id="0"/></w:p>
    <w:sectPr/>
  </w:body>
</w:document>"#
            .into(),
        ..Parts::default()
    };
    let (_temp, input) = fixture_with_parts(&parts);
    let output_dir = tempfile::tempdir().expect("output dir");
    let output = output_dir.path().join("anchor.md");

    let report = to_markdown(&input, &output).expect("DOCX markdown conversion");

    let markdown = fs::read_to_string(&output).expect("read output markdown");
    assert!(markdown.contains("See [Chapter 1](<#_Toc1>)"), "{markdown}");
    let diagnostics = report.document.expect("document report").diagnostics;
    assert!(
        diagnostics
            .iter()
            .all(|d| d.construct != "unsafe hyperlink target"),
        "{diagnostics:?}"
    );
}

#[test]
fn markdown_keeps_the_resolved_target_of_an_anchored_relationship_hyperlink() {
    let parts = Parts {
        document_rels: DOCUMENT_RELS.replace(
            "</Relationships>",
            concat!(
                "  <Relationship Id=\"rPage\" ",
                "Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink\" ",
                "TargetMode=\"External\" Target=\"https://example.invalid/page\"/>\n</Relationships>",
            ),
        ),
        document: r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <w:body>
    <w:p><w:hyperlink r:id="rPage" w:anchor="section2"><w:r><w:t>Section link</w:t></w:r></w:hyperlink></w:p>
    <w:sectPr/>
  </w:body>
</w:document>"#
            .into(),
        ..Parts::default()
    };
    let (_temp, input) = fixture_with_parts(&parts);
    let output_dir = tempfile::tempdir().expect("output dir");
    let output = output_dir.path().join("anchored.md");

    to_markdown(&input, &output).expect("DOCX markdown conversion");

    let markdown = fs::read_to_string(&output).expect("read output markdown");
    assert!(
        markdown.contains("[Section link](<https://example.invalid/page#section2>)"),
        "expected the resolved target with its anchor, got:\n{markdown}"
    );
}

#[test]
fn literal_entity_text_in_hyperlink_targets_survives_docx_markdown_docx() {
    let targets = [
        "https://example.invalid/?x=&copy;",
        "https://example.invalid/?x=&#65;",
        "https://example.invalid/?a=1&b=2",
    ];
    let mut rels = String::new();
    let mut body = String::new();
    for (index, target) in targets.iter().enumerate() {
        rels.push_str(&format!(
            "<Relationship Id=\"rEnt{index}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink\" TargetMode=\"External\" Target=\"{}\"/>",
            target.replace('&', "&amp;")
        ));
        body.push_str(&format!(
            "<w:p><w:hyperlink r:id=\"rEnt{index}\"><w:r><w:t>label{index}</w:t></w:r></w:hyperlink></w:p>"
        ));
    }
    let parts = Parts {
        document_rels: DOCUMENT_RELS.replace("</Relationships>", &format!("{rels}</Relationships>")),
        document: format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><w:body>{body}<w:sectPr/></w:body></w:document>"
        ),
        ..Parts::default()
    };
    let (_temp, input) = fixture_with_parts(&parts);
    let markdown = input.with_extension("md");
    let reread = input.with_file_name("reread.docx");
    for (from, to, format) in [
        (&input, &markdown, OutputFormat::Markdown),
        (&markdown, &reread, OutputFormat::Docx),
    ] {
        let options = options_for(format);
        iqleb_core::convert(from, to, &options, |_| {}).expect("conversion");
    }

    let document = iqleb_core::rich_content::read_docx(&reread)
        .expect("reopen DOCX")
        .document;
    let found: Vec<String> = document.sections[0]
        .blocks
        .iter()
        .filter_map(|block| match block {
            iqleb_core::rich_content::DocumentBlock::Paragraph(paragraph) => paragraph
                .runs
                .iter()
                .find_map(|run| run.link.as_ref().map(|link| link.target.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(found, targets);
}
