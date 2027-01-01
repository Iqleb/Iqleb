pub(super) use crate::common::dirs::names as directory_entries;
use crate::docx_import_support::{
    fixture, Parts, CONTENT_TYPES, CORE_PROPERTIES, DOCUMENT_RELS, FOOTER, HEADER, IMAGE_BYTES,
    ROOT_RELS,
};
use iqleb_core::rich_content::{read_docx, Document};
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

pub(super) const STYLE_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles";

pub(super) fn package_entries(
    main: &str,
    document: &str,
    styles: Option<&str>,
) -> Vec<(String, Vec<u8>)> {
    let up = "../".repeat(main.matches('/').count());
    let rels_path = match main.rsplit_once('/') {
        Some((folder, name)) => format!("{folder}/_rels/{name}.rels"),
        None => format!("_rels/{main}.rels"),
    };
    let styles_relationship = styles
        .map(|_| {
            format!(r#"<Relationship Id="rStyles" Type="{STYLE_TYPE}" Target="{up}styles/s.xml"/>"#)
        })
        .unwrap_or_default();
    let document_rels = DOCUMENT_RELS
        .replace("Target=\"media/", &format!("Target=\"{up}word/media/"))
        .replace(
            "Target=\"header1.xml",
            &format!("Target=\"{up}word/header1.xml"),
        )
        .replace(
            "Target=\"footer1.xml",
            &format!("Target=\"{up}word/footer1.xml"),
        )
        .replace(
            "</Relationships>",
            &format!("{styles_relationship}</Relationships>"),
        );
    let mut entries = vec![
        (
            "[Content_Types].xml".to_owned(),
            CONTENT_TYPES
                .replace("/word/document.xml", &format!("/{main}"))
                .into_bytes(),
        ),
        (
            "_rels/.rels".to_owned(),
            ROOT_RELS
                .replace(
                    "Target=\"word/document.xml\"",
                    &format!("Target=\"{main}\""),
                )
                .into_bytes(),
        ),
        (main.to_owned(), document.as_bytes().to_vec()),
        (rels_path, document_rels.into_bytes()),
        ("word/header1.xml".to_owned(), HEADER.as_bytes().to_vec()),
        ("word/footer1.xml".to_owned(), FOOTER.as_bytes().to_vec()),
        (
            "docProps/core.xml".to_owned(),
            CORE_PROPERTIES.as_bytes().to_vec(),
        ),
        ("word/media/image1.png".to_owned(), IMAGE_BYTES.to_vec()),
    ];
    if let Some(styles) = styles {
        entries.push(("styles/s.xml".to_owned(), styles.as_bytes().to_vec()));
    }
    entries
}

pub(super) fn write_entries(entries: &[(String, Vec<u8>)]) -> (TempDir, PathBuf) {
    let temp = tempfile::tempdir().expect("fixture directory");
    let path = temp.path().join("package.docx");
    let mut zip = ZipWriter::new(File::create(&path).expect("create DOCX fixture"));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, bytes) in entries {
        zip.start_file(name, options).expect("start DOCX part");
        zip.write_all(bytes).expect("write DOCX part");
    }
    zip.finish().expect("finish DOCX fixture");
    (temp, path)
}

pub(super) fn baseline_document() -> Document {
    let (_temp, path) = fixture(&Parts::default());
    read_docx(&path).expect("baseline DOCX imports").document
}
