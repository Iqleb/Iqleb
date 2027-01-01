use super::docx_import_support::{
    anchor_hyperlink_parts, body_paragraphs, diagnostic_constructs, fixture, paragraph_texts,
    Parts, DOCUMENT_RELS, RELATIONSHIPS,
};
use iqleb_core::rich_content::read_docx;
use iqleb_core::rich_content::write_docx as write_canonical_docx;
use iqleb_core::rich_content::DiagnosticCode;
use iqleb_core::rich_content::Document;

fn link_targets(document: &Document) -> Vec<&str> {
    body_paragraphs(document)
        .flat_map(|paragraph| &paragraph.runs)
        .filter_map(|run| run.link.as_ref())
        .map(|link| link.target.as_str())
        .collect()
}

#[test]
fn relationship_hyperlinks_with_anchors_keep_their_resolved_target() {
    let (temp, path) = fixture(&anchor_hyperlink_parts());
    let report = read_docx(&path).expect("hyperlink fixture imports");

    let targets = link_targets(&report.document);
    assert_eq!(
        targets,
        [
            "https://example.invalid/page#section2",
            "https://example.invalid/report?q=1#top",
            "https://example.invalid/page",
        ]
    );

    let output = temp.path().join("roundtrip.docx");
    write_canonical_docx(&report.document, &output)
        .expect("a resolved hyperlink target must not be refused");
    let roundtrip = read_docx(&output).expect("roundtrip DOCX reopens");
    let reopened = link_targets(&roundtrip.document);
    assert_eq!(
        reopened,
        [
            "https://example.invalid/page#section2",
            "https://example.invalid/report?q=1#top",
            "https://example.invalid/page",
        ]
    );
}

fn with_document_relationship(mut parts: Parts, relationship: &str) -> Parts {
    parts.document_rels = parts.document_rels.replace(
        "</Relationships>",
        &format!("{relationship}</Relationships>"),
    );
    parts
}

fn relationships_part(relationship: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{relationship}</Relationships>"#
    )
}

fn embedded_workbook_parts() -> Parts {
    let mut parts = with_document_relationship(
        Parts::default(),
        &format!(
            r#"<Relationship Id="rChart" Type="{RELATIONSHIPS}/chart" Target="charts/chart1.xml"/>"#
        ),
    );
    parts.extra = vec![
        (
            "word/charts/chart1.xml",
            r#"<?xml version="1.0" encoding="UTF-8"?><c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"/>"#.to_owned(),
        ),
        (
            "word/charts/_rels/chart1.xml.rels",
            relationships_part(&format!(
                r#"<Relationship Id="rPackage" Type="{RELATIONSHIPS}/package" Target="../embeddings/Microsoft_Excel_Worksheet.xlsx"/>"#
            )),
        ),
        (
            "word/embeddings/Microsoft_Excel_Worksheet.xlsx",
            format!("PK\u{5}\u{6}{}", "\0".repeat(18)),
        ),
    ];
    parts
}

#[test]
fn a_chart_data_workbook_does_not_refuse_the_document() {
    let parts = embedded_workbook_parts();
    let (_temp, path) = fixture(&parts);
    read_docx(&path).expect("a chart's data workbook is never read");
}

#[test]
fn an_attached_template_outside_the_package_does_not_refuse_the_document() {
    let parts = Parts {
        extra: vec![
        (
            "word/settings.xml",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>"#.to_owned(),
        ),
        (
            "word/_rels/settings.xml.rels",
            relationships_part(&format!(
                r#"<Relationship Id="rTemplate" Type="{RELATIONSHIPS}/attachedTemplate" Target="file:///C:/Users/alice/AppData/Roaming/Microsoft/Templates/Report.dotx" TargetMode="External"/>"#
            )),
        ),
        ],
        ..Parts::default()
    };
    let (_temp, path) = fixture(&parts);
    read_docx(&path).expect("an attached template is never opened");
}

#[test]
fn links_with_other_schemes_keep_their_text_and_drop_their_target() {
    for target in [
        "mailto:sales@example.com?subject=Order",
        "tel:+15551234567",
        "ftp://example.invalid/report.csv",
    ] {
        let mut parts = Parts::default();
        parts.document_rels = parts
            .document_rels
            .replace("mailto:reader@example.invalid", target);
        let (_temp, path) = fixture(&parts);
        let report = read_docx(&path).unwrap_or_else(|error| panic!("{target}: {error}"));

        let runs = body_paragraphs(&report.document)
            .flat_map(|paragraph| paragraph.runs.iter())
            .map(|run| (run.text.as_str(), run.link.is_some()))
            .collect::<Vec<_>>();
        assert!(runs.contains(&("Mail link", false)), "{target}: {runs:?}");
        assert!(runs.contains(&("HTTPS link", true)), "{target}: {runs:?}");
        assert!(
            report.document.diagnostics.iter().any(|diagnostic| {
                diagnostic.code == DiagnosticCode::ExternalResource
                    && diagnostic.construct == "unsafe hyperlink target"
            }),
            "{target}: {:?}",
            diagnostic_constructs(&report.document)
        );
    }
}

#[test]
fn document_library_metadata_with_a_processing_instruction_does_not_refuse_the_document() {
    let mut parts = with_document_relationship(
        Parts::default(),
        &format!(
            r#"<Relationship Id="rCustom" Type="{RELATIONSHIPS}/customXml" Target="../customXml/item9.xml"/>"#
        ),
    );
    parts.extra = vec![(
        "customXml/item9.xml",
        r#"<?xml version="1.0" encoding="UTF-8"?><?mso-contentType ?><FormTemplates xmlns="http://schemas.microsoft.com/sharepoint/v3/contenttype/forms"><Display>DocumentLibraryForm</Display></FormTemplates>"#.to_owned(),
    )];
    let (_temp, path) = fixture(&parts);
    read_docx(&path).expect("document-library metadata is never read");
}

#[test]
fn a_package_absolute_relationship_target_resolves_from_the_package_root() {
    let mut parts = Parts::default();
    parts.root_rels = parts.root_rels.replace(
        r#"Target="word/document.xml""#,
        r#"Target="/word/document.xml""#,
    );
    let (_temp, path) = fixture(&parts);
    let report = read_docx(&path).expect("a rooted target names a part inside the package");
    assert!(paragraph_texts(&report.document)
        .iter()
        .any(|text| text.contains("Mail link")));
}

#[test]
fn an_embedded_workbook_reached_from_outside_a_chart_is_still_refused() {
    let shared = with_document_relationship(
        embedded_workbook_parts(),
        &format!(
            r#"<Relationship Id="rObject" Type="{RELATIONSHIPS}/package" Target="embeddings/Microsoft_Excel_Worksheet.xlsx"/>"#
        ),
    );
    let orphan = Parts {
        extra: vec![(
            "word/embeddings/Book.xlsx",
            format!("PK\u{5}\u{6}{}", "\0".repeat(18)),
        )],
        ..Parts::default()
    };
    for parts in [shared, orphan] {
        let (_temp, path) = fixture(&parts);
        let error = read_docx(&path).expect_err("an embedded object is refused");
        assert_eq!(error.kind(), "active-content", "{error}");
    }
}

const OTHER_FILE_TARGETS: [&str; 6] = [
    "other.docx",
    "../specs/spec.pdf",
    "file:///C:/Docs/x.docx",
    "C:\\Docs\\x.docx",
    "\\\\server\\share\\x.docx",
    "//server/share/x.docx",
];

fn other_file_link_parts(target: &str, link: &str) -> Parts {
    Parts {
        document_rels: DOCUMENT_RELS.replace(
            "</Relationships>",
            &format!(
                r#"<Relationship Id="rL" Type="{RELATIONSHIPS}/hyperlink" Target="{target}" TargetMode="External"/></Relationships>"#
            ),
        ),
        document: format!(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:body><w:p><w:r><w:t xml:space="preserve">See </w:t></w:r>{link}<w:r><w:t xml:space="preserve"> now</w:t></w:r></w:p></w:body></w:document>"#
        ),
        ..Parts::default()
    }
}

fn assert_text_kept_target_dropped_with_one_warning(parts: &Parts, label: &str) {
    let (_temp, path) = fixture(parts);
    let report = read_docx(&path).unwrap_or_else(|error| panic!("{label}: {error}"));
    assert_eq!(
        paragraph_texts(&report.document),
        ["See the spec now"],
        "{label}"
    );
    assert!(
        body_paragraphs(&report.document)
            .flat_map(|paragraph| paragraph.runs.iter())
            .all(|run| run.link.is_none()),
        "{label}"
    );
    let warnings = report
        .document
        .diagnostics
        .iter()
        .filter(|diagnostic| {
            diagnostic.code == DiagnosticCode::ExternalResource
                && diagnostic.construct == "unsafe hyperlink target"
        })
        .count();
    assert_eq!(
        warnings,
        1,
        "{label}: {:?}",
        diagnostic_constructs(&report.document)
    );
}

#[test]
fn a_relationship_hyperlink_to_another_file_keeps_its_text_and_drops_its_target() {
    for target in OTHER_FILE_TARGETS {
        for link in [
            r#"<w:hyperlink r:id="rL"><w:r><w:t>the spec</w:t></w:r></w:hyperlink>"#,
            r#"<w:hyperlink r:id="rL" w:anchor="bm"><w:r><w:t>the spec</w:t></w:r></w:hyperlink>"#,
        ] {
            assert_text_kept_target_dropped_with_one_warning(
                &other_file_link_parts(target, link),
                &format!("{target} {link}"),
            );
        }
    }
}

#[test]
fn a_field_hyperlink_to_another_file_keeps_its_text_and_drops_its_target() {
    for target in OTHER_FILE_TARGETS {
        let link = format!(
            r#"<w:fldSimple w:instr=' HYPERLINK "{target}" '><w:r><w:t>the spec</w:t></w:r></w:fldSimple>"#
        );
        let mut parts = other_file_link_parts(target, &link);
        parts.document_rels = DOCUMENT_RELS.to_owned();
        assert_text_kept_target_dropped_with_one_warning(&parts, &format!("{target} field"));
    }
}

#[test]
fn an_external_relationship_that_is_not_a_hyperlink_is_still_refused() {
    for kind in ["image", "oleObject", "footer"] {
        let mut parts = other_file_link_parts("other.docx", "");
        parts.document_rels = parts
            .document_rels
            .replace("/hyperlink\"", &format!("/{kind}\""));
        let (_temp, path) = fixture(&parts);
        let error = read_docx(&path).expect_err(kind);
        assert_eq!(error.kind(), "external-resource", "{kind}: {error}");
    }
}

#[test]
fn an_http_or_mailto_relationship_target_that_is_not_inert_is_dropped_with_one_warning() {
    let mut targets = Vec::new();
    for hazard in ["\\", "&#9;", "&#10;", "&#13;", "&#127;"] {
        targets.push(format!("https://example.invalid/a{hazard}b"));
        targets.push(format!("http://example.invalid/a{hazard}b"));
        targets.push(format!("mailto:a{hazard}b@example.invalid"));
    }
    for target in [
        "http:///x",
        "https://",
        "mailto://reader@example.invalid",
        "mailto:reader/x@example.invalid",
    ] {
        targets.push(target.to_owned());
    }
    for target in &targets {
        assert_text_kept_target_dropped_with_one_warning(
            &other_file_link_parts(
                target,
                r#"<w:hyperlink r:id="rL"><w:r><w:t>the spec</w:t></w:r></w:hyperlink>"#,
            ),
            target,
        );
    }
}
