pub(super) use crate::common::rich::{
    body_paragraphs, diagnostic_constructs, text, PNG as IMAGE_BYTES,
};
use crate::common::{to_markdown, to_plain_text};
use iqleb_core::rich_content::read_docx;
use iqleb_core::rich_content::Document;
use iqleb_core::rich_content::DocumentBlock;
use std::fs::File;
use std::fs::{self};
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::CompressionMethod;
use zip::ZipWriter;

pub(super) const CONTENT_TYPES: &str = include_str!("fixtures/docx/content-types.xml");
pub(super) const ROOT_RELS: &str = include_str!("fixtures/docx/root-rels.xml");
pub(super) const DOCUMENT_RELS: &str = include_str!("fixtures/docx/document-rels.xml");
pub(super) const DOCUMENT: &str = include_str!("fixtures/docx/document.xml");
pub(super) const HEADER: &str = include_str!("fixtures/docx/header.xml");
pub(super) const FOOTER: &str = include_str!("fixtures/docx/footer.xml");
pub(super) const CORE_PROPERTIES: &str = include_str!("fixtures/docx/core-properties.xml");
pub(super) const WORD_CHARACTERS: &str = include_str!("fixtures/docx/word-characters.xml");
pub(super) const LIST_STYLES: &str = include_str!("fixtures/docx/list-styles.xml");
pub(super) const LIST_NUMBERING: &str = include_str!("fixtures/docx/list-numbering.xml");

#[derive(Clone)]
pub(super) struct Parts {
    pub(super) content_types: String,
    pub(super) root_rels: String,
    pub(super) document_rels: String,
    pub(super) document: String,
    pub(super) header: String,
    pub(super) footer: String,
    pub(super) with_image: bool,
    pub(super) extra: Vec<(&'static str, String)>,
}

impl Default for Parts {
    fn default() -> Self {
        Self {
            content_types: CONTENT_TYPES.to_owned(),
            root_rels: ROOT_RELS.to_owned(),
            document_rels: DOCUMENT_RELS.to_owned(),
            document: DOCUMENT.to_owned(),
            header: HEADER.to_owned(),
            footer: FOOTER.to_owned(),
            with_image: true,
            extra: Vec::new(),
        }
    }
}

pub(super) fn fixture(parts: &Parts) -> (TempDir, PathBuf) {
    let temp = tempfile::tempdir().expect("fixture directory");
    let path = temp.path().join("representative.docx");
    write_docx(&path, parts);
    (temp, path)
}

pub(super) fn write_docx(path: &Path, parts: &Parts) {
    let file = File::create(path).expect("create DOCX fixture");
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, bytes) in [
        ("[Content_Types].xml", parts.content_types.as_bytes()),
        ("_rels/.rels", parts.root_rels.as_bytes()),
        ("word/document.xml", parts.document.as_bytes()),
        (
            "word/_rels/document.xml.rels",
            parts.document_rels.as_bytes(),
        ),
        ("word/header1.xml", parts.header.as_bytes()),
        ("word/footer1.xml", parts.footer.as_bytes()),
        ("docProps/core.xml", CORE_PROPERTIES.as_bytes()),
    ]
    .into_iter()
    .chain(
        parts
            .with_image
            .then_some(("word/media/image1.png", IMAGE_BYTES)),
    )
    .chain(
        parts
            .extra
            .iter()
            .map(|(name, xml)| (*name, xml.as_bytes())),
    ) {
        zip.start_file(name, options).expect("start DOCX part");
        zip.write_all(bytes).expect("write DOCX part");
    }
    zip.finish().expect("finish DOCX fixture");
}

pub(super) const ANCHOR_HYPERLINK_RELS: &str = r#"
  <Relationship Id="rPage" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" TargetMode="External" Target="https://example.invalid/page"/>
"#;

pub(super) const ANCHOR_HYPERLINK_DOCUMENT: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <w:body>
    <w:p><w:hyperlink r:id="rPage" w:anchor="section2"><w:r><w:t>Section link</w:t></w:r></w:hyperlink></w:p>
    <w:p><w:hyperlink r:id="rHttps" w:anchor="section2"><w:r><w:t>Fragment link</w:t></w:r></w:hyperlink></w:p>
    <w:p><w:hyperlink r:id="rPage" w:anchor="not a bookmark"><w:r><w:t>Unusable anchor</w:t></w:r></w:hyperlink></w:p>
    <w:sectPr/>
  </w:body>
</w:document>"#;

pub(super) fn anchor_hyperlink_parts() -> Parts {
    Parts {
        document_rels: DOCUMENT_RELS.replace(
            "</Relationships>",
            &format!("{ANCHOR_HYPERLINK_RELS}</Relationships>"),
        ),
        document: ANCHOR_HYPERLINK_DOCUMENT.to_owned(),
        ..Parts::default()
    }
}

pub(super) fn paragraph_texts(document: &Document) -> Vec<String> {
    body_paragraphs(document).map(text).collect()
}

pub(super) fn document_parts(document: &str) -> Parts {
    Parts {
        document: document.to_owned(),
        ..Parts::default()
    }
}

pub(super) fn body_document(body: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:v="urn:schemas-microsoft-com:vml" xmlns:w16se="http://schemas.microsoft.com/office/word/2015/wordml/symex" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape">
  <w:body>{body}<w:sectPr/></w:body>
</w:document>"#
    )
}

pub(super) fn texts(rows: &[&[&str]]) -> Vec<Vec<String>> {
    rows.iter()
        .map(|row| row.iter().map(|text| (*text).to_owned()).collect())
        .collect()
}

pub(super) const LIST_CONTENT_TYPES: &str = r#"<Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/>"#;
pub(super) const LIST_RELS: &str = r#"<Relationship Id="rStyles" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rNumbering" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/>"#;

pub(super) fn list_parts() -> Parts {
    Parts {
        content_types: CONTENT_TYPES.replace("</Types>", &format!("{LIST_CONTENT_TYPES}</Types>")),
        document_rels: DOCUMENT_RELS
            .replace("</Relationships>", &format!("{LIST_RELS}</Relationships>")),
        extra: vec![
            ("word/styles.xml", LIST_STYLES.to_owned()),
            ("word/numbering.xml", LIST_NUMBERING.to_owned()),
        ],
        ..Parts::default()
    }
}

pub(super) fn list_body_parts(body: &str) -> Parts {
    Parts {
        document: body_document(body),
        ..list_parts()
    }
}

pub(super) fn list_outputs(path: &Path) -> (String, String) {
    let output = tempfile::tempdir().expect("output directory");
    let markdown = output.path().join("list.md");
    let text = output.path().join("list.txt");
    to_markdown(path, &markdown).expect("DOCX Markdown conversion");
    to_plain_text(path, &text).expect("DOCX plain-text conversion");
    (
        fs::read_to_string(markdown).expect("Markdown output"),
        fs::read_to_string(text).expect("plain-text output"),
    )
}

pub(super) fn list_item(properties: &str, text: &str) -> String {
    format!(r#"<w:p><w:pPr>{properties}</w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#)
}

pub(super) fn numbered(num_id: u32, level: u8, text: &str) -> String {
    list_item(
        &format!(r#"<w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="{num_id}"/></w:numPr>"#),
        text,
    )
}

pub(super) fn styled(style: &str, text: &str) -> String {
    list_item(&format!(r#"<w:pStyle w:val="{style}"/>"#), text)
}

pub(super) fn list_parts_with_styles(body: &str, styles: String) -> Parts {
    Parts {
        document: body_document(body),
        extra: vec![
            ("word/styles.xml", styles),
            ("word/numbering.xml", LIST_NUMBERING.to_owned()),
        ],
        ..list_parts()
    }
}

pub(super) const RELATIONSHIPS: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

pub(super) fn table_document(body: &str) -> String {
    body_document(body).replacen(
        "<w:document ",
        r#"<w:document xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" "#,
        1,
    )
}

pub(super) fn table_cell_texts(document: &Document) -> Vec<Vec<Vec<String>>> {
    document
        .sections
        .iter()
        .flat_map(|section| &section.blocks)
        .filter_map(|block| match block {
            DocumentBlock::Table(table) => Some(
                table
                    .rows
                    .iter()
                    .map(|row| {
                        row.cells
                            .iter()
                            .map(|cell| {
                                cell.paragraphs
                                    .iter()
                                    .map(|paragraph| {
                                        paragraph
                                            .runs
                                            .iter()
                                            .map(|run| run.text.as_str())
                                            .collect::<String>()
                                    })
                                    .collect::<Vec<_>>()
                                    .join("/")
                            })
                            .collect()
                    })
                    .collect(),
            ),
            _ => None,
        })
        .collect()
}

pub(super) fn cell(text: &str) -> String {
    format!("<w:tc><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:tc>")
}

pub(super) fn row(cells: &[String]) -> String {
    format!("<w:tr>{}</w:tr>", cells.concat())
}

pub(super) fn spanned_cell(text: &str, properties: &str) -> String {
    format!("<w:tc><w:tcPr>{properties}</w:tcPr><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:tc>")
}

pub(super) const PICTURE: &str = r#"<w:r><w:drawing><wp:inline><wp:docPr id="1" name="Picture 1"/><a:graphic><a:graphicData><a:blip r:embed="rImage"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"#;

pub(super) fn issue_720_body() -> String {
    let merged = format!(
        "<w:tbl>{}{}</w:tbl>",
        row(&[spanned_cell(
            "Quarterly results",
            r#"<w:gridSpan w:val="3"/>"#
        )]),
        row(&[cell("Q1"), cell("Q2"), cell("Q3")]),
    );
    let one = r#"<w:gridSpan w:val="1"/>"#;
    let no_op = format!(
        "<w:tbl>{}{}</w:tbl>",
        row(&[spanned_cell("Item", one), spanned_cell("Price", one)]),
        row(&[spanned_cell("Tea", one), spanned_cell("3.00", one)]),
    );
    let picture = format!(
        "<w:tbl>{}{}</w:tbl>",
        row(&[format!("<w:tc><w:p>{PICTURE}</w:p></w:tc>"), cell("Logo")]),
        row(&[cell("Coffee"), cell("4.50")]),
    );
    let paragraphs = format!(
        "<w:tbl>{}{}</w:tbl>",
        row(&[cell("Name"), cell("Address")]),
        row(&[
            cell("Alice"),
            "<w:tc><w:p><w:r><w:t>1 Main St</w:t></w:r></w:p><w:p><w:r><w:t>Springfield</w:t></w:r></w:p></w:tc>"
                .to_owned()
        ]),
    );
    format!("{merged}<w:p/>{no_op}<w:p/>{picture}<w:p/>{paragraphs}")
}

pub(super) fn paragraph(properties: &str, text: &str) -> String {
    format!(r#"<w:p>{properties}<w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p>"#)
}

pub(super) fn character(style: &str) -> String {
    format!(r#"<w:rStyle w:val="{style}"/>"#)
}

pub(super) const NOTES_NAMESPACE: &str =
    r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;
pub(super) const FOOTNOTE_REFERENCE: &str = r#"<w:r><w:rPr><w:rStyle w:val="FootnoteReference"/></w:rPr><w:footnoteReference w:id="ID"/></w:r>"#;
pub(super) const NOTE_MARK: &str =
    r#"<w:r><w:rPr><w:rStyle w:val="FootnoteReference"/></w:rPr><w:footnoteRef/></w:r>"#;

pub(super) fn note_reference(kind: &str, id: &str) -> String {
    FOOTNOTE_REFERENCE
        .replace("footnote", kind)
        .replace("ID", id)
}

pub(super) fn note(kind: &str, id: &str, kind_attribute: &str, body: &str) -> String {
    format!(r#"<w:{kind} {kind_attribute} w:id="{id}">{body}</w:{kind}>"#)
}

pub(super) fn notes_part(kind: &str, notes: &str) -> (&'static str, String) {
    let name = if kind == "footnote" {
        "word/footnotes.xml"
    } else {
        "word/endnotes.xml"
    };
    (
        name,
        format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:{kind}s {NOTES_NAMESPACE}>{notes}</w:{kind}s>"#
        ),
    )
}

pub(super) fn notes_parts(body: &str, notes: Vec<(&'static str, String)>) -> Parts {
    let mut parts = document_parts(&body_document(body));
    for (name, _) in &notes {
        let (file, kind, content_type) = if name.ends_with("footnotes.xml") {
            ("footnotes.xml", "footnotes", "footnotes")
        } else {
            ("endnotes.xml", "endnotes", "endnotes")
        };
        parts.document_rels = parts.document_rels.replace(
            "</Relationships>",
            &format!(
                r#"<Relationship Id="r{kind}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}" Target="{file}"/></Relationships>"#
            ),
        );
        parts.content_types = parts.content_types.replace(
            "</Types>",
            &format!(
                r#"<Override PartName="/word/{file}" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.{content_type}+xml"/></Types>"#
            ),
        );
    }
    parts.extra = notes;
    parts
}

pub(super) fn read_notes(parts: &Parts) -> Document {
    let (_temp, path) = fixture(parts);
    read_docx(&path).expect("DOCX with notes imports").document
}
