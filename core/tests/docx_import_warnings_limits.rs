use super::docx_import_support::{
    body_document, diagnostic_constructs, document_parts, fixture, Parts, HEADER,
};
use crate::common;
use iqleb_core::rich_content::read_docx;

#[test]
fn unknown_children_of_hyperlinks_and_tables_warn_instead_of_vanishing() {
    let body = r#"<w:p><w:hyperlink w:anchor="top"><w:hyperlinkFuture/><w:r><w:t>link</w:t></w:r></w:hyperlink></w:p>
<w:tbl><w:tblFuture/><w:tr><w:trFuture/><w:tc><w:tcFuture/><w:p><w:r><w:t>cell</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#;
    let (_temp, path) = fixture(&document_parts(&body_document(body)));
    let report = read_docx(&path).expect("unknown children import");
    assert_eq!(
        diagnostic_constructs(&report.document),
        ["hyperlinkFuture", "tblFuture", "tcFuture", "trFuture"]
    );
}

#[test]
fn only_more_than_1024_distinct_warnings_refuse_the_import() {
    let repeated_symbols = |codes: std::ops::Range<u32>| {
        let symbols = codes
            .map(|code| format!(r#"<w:sym w:font="Wingdings 2" w:char="{code:04X}"/>"#))
            .collect::<String>();
        body_document(&format!("<w:p><w:r>{symbols}{symbols}</w:r></w:p>"))
    };

    let (_temp, path) = fixture(&document_parts(&repeated_symbols(0xF000..0xF400)));
    let report = read_docx(&path).expect("1,024 distinct warnings must not refuse the import");
    assert_eq!(report.document.diagnostics.len(), 1024);

    let (_temp, path) = fixture(&document_parts(&repeated_symbols(0xF000..0xF401)));
    let error = read_docx(&path).expect_err("1,025 distinct warnings must refuse the import");
    assert_eq!(error.kind(), "limit-exceeded", "{error}");
    assert!(
        error
            .to_string()
            .contains("DOCX structured diagnostics is 1025, above the 1024 limit"),
        "{error}"
    );
}

#[test]
fn a_repeated_warning_is_reported_once_in_each_part() {
    let parts = Parts {
        header: HEADER.replace(
            "</w:p>",
            "<w:ins><w:r><w:t>first</w:t></w:r></w:ins><w:ins><w:r><w:t>second</w:t></w:r></w:ins></w:p>",
        ),
        ..Parts::default()
    };
    let (_temp, path) = fixture(&parts);
    let report =
        read_docx(&path).expect("tracked insertions in a header must not refuse the import");
    let located = report
        .document
        .diagnostics
        .iter()
        .map(|diagnostic| {
            (
                diagnostic.location.package_part.as_deref(),
                diagnostic.construct.as_str(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        located,
        [
            (Some("word/document.xml"), "drawing layout"),
            (Some("word/document.xml"), "tracked changes"),
            (Some("word/header1.xml"), "tracked changes"),
        ]
    );
}

#[test]
fn read_docx_still_refuses_pictures_beyond_the_media_budget() {
    let temp = tempfile::tempdir().expect("fixture directory");
    let path = common::photo_docx::write_photo_report(temp.path());

    let error = read_docx(&path).expect_err("oversized media is refused");

    assert!(error.to_string().contains("retained embedded media bytes"));
}
