use crate::common::parallel;
use crate::common::to_markdown;
use iqleb_core::IqlebError;
use std::fs;
use std::io::{Cursor, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/></Types>"#;
const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rMain" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
const DOCUMENT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rStyles" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#;
const DOCUMENT: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Title</w:t></w:r></w:p><w:p><w:r><w:t>Body text</w:t></w:r></w:p></w:body></w:document>"#;
const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style><w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:pPr><w:outlineLvl w:val="0"/></w:pPr></w:style></w:styles>"#;
const LIBRARY_TEXT: [&str; 4] = ["invalid attribute", "deflate", "checksum", "attribute key"];

fn docx_bytes() -> Vec<u8> {
    package(DOCUMENT.to_owned(), STYLES.to_owned())
}

fn large_docx_bytes() -> Vec<u8> {
    let paragraphs: String = (0..300)
        .map(|n| {
            format!(
                r#"<w:p><w:r><w:t>Line {n} {}</w:t></w:r></w:p>"#,
                n * 7919 % 10007
            )
        })
        .collect();
    let document = DOCUMENT.replace("<w:p><w:r><w:t>Body text</w:t></w:r></w:p>", &paragraphs);
    let styles: String = (0..120)
        .map(|n| {
            format!(
                r#"<w:style w:type="paragraph" w:styleId="S{n}"><w:name w:val="s{n}"/></w:style>"#
            )
        })
        .collect();
    package(
        document,
        STYLES.replace("</w:styles>", &format!("{styles}</w:styles>")),
    )
}

fn package(document: String, styles: String) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, body) in [
        ("[Content_Types].xml", CONTENT_TYPES),
        ("_rels/.rels", ROOT_RELS),
        ("word/_rels/document.xml.rels", DOCUMENT_RELS),
        ("word/document.xml", document.as_str()),
        ("word/styles.xml", styles.as_str()),
    ] {
        writer.start_file(name, options).expect("start entry");
        writer.write_all(body.as_bytes()).expect("write entry");
    }
    writer.finish().expect("finish package").into_inner()
}

fn refusal(bytes: &[u8], directory: &Path) -> Option<IqlebError> {
    let input = directory.join("damaged.docx");
    fs::write(&input, bytes).expect("write damaged package");
    to_markdown(&input, &directory.join("damaged.md")).err()
}

fn message(bytes: &[u8], directory: &Path) -> Option<String> {
    refusal(bytes, directory).map(|error| error.to_string())
}

fn tagged_foreign(error: &IqlebError) -> bool {
    error
        .fields()
        .iter()
        .any(|(key, value)| *key == "detailTag" && value == "foreign")
}

fn sweep(test: &str, original: &[u8], stride: usize) {
    let steps = original.len().div_ceil(stride);
    let swept = parallel::in_processes(test, 0..steps, |steps| {
        sweep_indexes(original, steps.map(|step| step * stride))
    });
    assert!(swept.is_none_or(|swept| swept == steps));
}

fn sweep_indexes(original: &[u8], indexes: impl Iterator<Item = usize>) -> usize {
    let directory = tempfile::tempdir().expect("scratch directory");
    assert_eq!(message(original, directory.path()), None);
    let mut offenders = Vec::new();
    let mut swept = 0;
    for index in indexes {
        swept += 1;
        let mut flipped = original.to_vec();
        flipped[index] ^= 0xff;
        let cut = original[..index].to_vec();
        for (kind, bytes) in [("flip", flipped), ("cut", cut)] {
            let refused = refusal(&bytes, directory.path());
            assert!(
                refused.is_some() || kind == "flip",
                "a cut to {index} bytes is read"
            );
            if let Some(error) = refused {
                let text = error.to_string();
                let io = error
                    .fields()
                    .iter()
                    .any(|(key, value)| *key == "code" && value == "io");
                if LIBRARY_TEXT.iter().any(|word| text.contains(word))
                    || (tagged_foreign(&error) && !io)
                {
                    offenders.push(format!("{kind} at {index}: {text}"));
                }
            }
        }
    }
    assert!(offenders.is_empty(), "{}", offenders.join("\n"));
    swept
}

#[test]
fn damaged_docx_never_shows_library_text() {
    sweep(
        "docx_damage_library_text::damaged_docx_never_shows_library_text",
        &docx_bytes(),
        1,
    );
}

#[test]
fn a_damaged_multi_entry_docx_never_shows_library_text() {
    sweep(
        "docx_damage_library_text::a_damaged_multi_entry_docx_never_shows_library_text",
        &large_docx_bytes(),
        3,
    );
}
