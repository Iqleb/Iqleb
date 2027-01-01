use super::support::*;
use crate::docx_import_support::{body_document, fixture, Parts, DOCUMENT, DOCUMENT_RELS};
use iqleb_core::rich_content::read_docx;
use std::fs;

#[test]
fn malformed_identity_and_wrong_relationship_types_are_refused() {
    let cases = [
        {
            let mut parts = Parts::default();
            parts.content_types = parts.content_types.replace(
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml",
                "application/xml",
            );
            parts
        },
        {
            let mut parts = Parts::default();
            parts.root_rels = parts.root_rels.replace("/officeDocument\"", "/image\"");
            parts
        },
        {
            let mut parts = Parts::default();
            parts.document_rels = parts.document_rels.replacen(
                "/image\" Target=\"media/image1.png",
                "/hyperlink\" Target=\"media/image1.png",
                1,
            );
            parts
        },
        {
            let mut parts = Parts::default();
            parts.document = parts.document.replace(
                "http://schemas.openxmlformats.org/wordprocessingml/2006/main",
                "urn:not-wordprocessingml",
            );
            parts
        },
    ];

    for parts in cases {
        let (_temp, path) = fixture(&parts);
        let error = read_docx(&path).expect_err("invalid DOCX must be refused");
        assert_eq!(error.kind(), "malformed", "{error}");
    }
}

#[test]
fn corrupt_zip_is_refused_without_side_effects() {
    let temp = tempfile::tempdir().expect("fixture directory");
    let path = temp.path().join("corrupt.docx");
    fs::write(&path, b"PK\x03\x04truncated").expect("write corrupt fixture");
    let before = fs::read(&path).expect("corrupt source bytes");
    let error = read_docx(&path).expect_err("corrupt ZIP must be refused");
    assert_eq!(error.kind(), "malformed");
    assert_eq!(error.to_string().matches(" at ").count(), 1, "{error}");
    assert_eq!(fs::read(&path).expect("corrupt source after read"), before);
    assert_eq!(directory_entries(temp.path()), ["corrupt.docx"]);
}

#[test]
fn a_relationships_part_outside_rels_refuses_naming_the_input() {
    let (_temp, path) = fixture(&Parts {
        extra: vec![("word/stray.rels", DOCUMENT_RELS.to_owned())],
        ..Parts::default()
    });
    let error = iqleb_core::rich_content::read_docx(&path).expect_err("stray rels part refuses");
    match error {
        iqleb_core::rich_content::DocxReadError::Refused { path: named, .. } => {
            assert_eq!(named, path.display().to_string());
            assert_ne!(named, "<package>");
        }
        other => panic!("expected refusal, found {other:?}"),
    }
}

fn replace_entry(
    entries: &mut [(String, Vec<u8>)],
    name: &str,
    edit: impl FnOnce(String) -> String,
) {
    let entry = entries
        .iter_mut()
        .find(|entry| entry.0 == name)
        .expect("entry to edit");
    entry.1 = edit(String::from_utf8(entry.1.clone()).expect("UTF-8 entry")).into_bytes();
}

#[test]
fn hostile_main_part_relationships_are_refused() {
    type Edit = fn(&mut Vec<(String, Vec<u8>)>);
    let cases: [(&str, &str, Edit); 8] = [
        ("escaping target", "unsafe-path", |entries| {
            replace_entry(entries, "_rels/.rels", |text| {
                text.replace("docs/main.xml", "../outside.xml")
            });
        }),
        ("missing target", "malformed", |entries| {
            replace_entry(entries, "_rels/.rels", |text| {
                text.replace("docs/main.xml", "docs/gone.xml")
            });
        }),
        ("external target", "external-resource", |entries| {
            replace_entry(entries, "_rels/.rels", |text| {
                text.replace(
                    "Target=\"docs/main.xml\"",
                    "TargetMode=\"External\" Target=\"https://example.invalid/main.xml\"",
                )
            });
        }),
        ("duplicated officeDocument", "malformed", |entries| {
            replace_entry(entries, "_rels/.rels", |text| {
                text.replace(
                    "</Relationships>",
                    r#"<Relationship Id="rTwo" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/header1.xml"/></Relationships>"#,
                )
            });
        }),
        ("duplicated relationship id", "malformed", |entries| {
            replace_entry(entries, "_rels/.rels", |text| {
                text.replace("rCore", "rMain")
            });
        }),
        ("cyclic relationships", "malformed", |entries| {
            entries.push((
                "word/_rels/header1.xml.rels".to_owned(),
                r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rBack" Type="urn:test" Target="../docs/main.xml"/></Relationships>"#.as_bytes().to_vec(),
            ));
        }),
        ("content type for another part", "malformed", |entries| {
            replace_entry(entries, "[Content_Types].xml", |text| {
                text.replace("/docs/main.xml", "/word/document.xml")
            });
        }),
        ("non-WordprocessingML main part", "malformed", |entries| {
            replace_entry(entries, "docs/main.xml", |text| {
                text.replace(
                    "http://schemas.openxmlformats.org/wordprocessingml/2006/main",
                    "urn:other",
                )
            });
        }),
    ];
    for (name, kind, edit) in cases {
        let mut entries = package_entries("docs/main.xml", DOCUMENT, None);
        edit(&mut entries);
        let (_temp, path) = write_entries(&entries);
        let error = read_docx(&path).expect_err(name);
        assert_eq!(error.kind(), kind, "{name}: {error}");
    }
}

fn family(name: &str, levels: usize) -> Vec<(String, Vec<u8>)> {
    let document = body_document(&format!(
        "{}<w:p><w:r><w:t>text</w:t></w:r></w:p>{}",
        "<w:sdt><w:sdtContent>".repeat(levels),
        "</w:sdtContent></w:sdt>".repeat(levels)
    ));
    package_entries(&format!("word/{name}"), &document, None)
}

#[test]
fn every_selected_part_passes_the_validation() {
    for name in ["main.xml", "main.part", "main"] {
        let (_temp, path) = write_entries(&family(name, 20));
        let error = read_docx(&path).expect_err("the part is over the limit");
        assert_eq!(error.kind(), "limit-exceeded", "{name}: {error}");
    }
}

#[test]
fn a_valid_selected_part_still_reads() {
    let read = |name| {
        let (_temp, path) = write_entries(&family(name, 2));
        read_docx(&path).expect("read the document").document
    };
    assert_eq!(read("main.part"), read("main.xml"));
}
