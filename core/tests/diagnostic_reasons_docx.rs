use crate::common::rich::PNG as IMAGE_BYTES;
use std::collections::BTreeSet;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;

use crate::common::reason_locales::assert_reasons;
use iqleb_core::rich_content::{diagnostic_reason_ids, read_docx, Diagnostic};
use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const CONTENT_TYPES: &str = include_str!("fixtures/docx/content-types.xml");
const ROOT_RELS: &str = include_str!("fixtures/docx/root-rels.xml");
const DOCUMENT_RELS: &str = include_str!("fixtures/docx/document-rels.xml");
const FOOTER: &str = include_str!("fixtures/docx/footer.xml");
const CORE_PROPERTIES: &str = include_str!("fixtures/docx/core-properties.xml");
const LIST_STYLES: &str = include_str!("fixtures/docx/list-styles.xml");
const LIST_NUMBERING: &str = include_str!("fixtures/docx/list-numbering.xml");
const HEADER_OPEN: &str =
    r#"<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#;
const PAGE_BREAK: &str = r#"<w:r><w:br w:type="page"/></w:r>"#;
const UNSAFE_RELATIONSHIP: &str = r#"<Relationship Id="rScript" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" TargetMode="External" Target="javascript:alert(1)"/>"#;

struct Package {
    body: String,
    header: String,
    extra: Vec<(String, String)>,
    content_types: String,
    rels: String,
}

fn package(body: &str) -> Package {
    Package {
        body: body.to_owned(),
        header: format!("{HEADER_OPEN}<w:p><w:r><w:t>Header</w:t></w:r></w:p></w:hdr>"),
        extra: Vec::new(),
        content_types: CONTENT_TYPES.to_owned(),
        rels: DOCUMENT_RELS.replace(
            "</Relationships>",
            &format!("{UNSAFE_RELATIONSHIP}</Relationships>"),
        ),
    }
}

fn with_part(mut package: Package, name: &str, relationship: &str, xml: String) -> Package {
    let file = name.trim_start_matches("word/");
    package.rels = package.rels.replace(
        "</Relationships>",
        &format!(
            r#"<Relationship Id="r{relationship}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/{relationship}" Target="{file}"/></Relationships>"#
        ),
    );
    package.content_types = package.content_types.replace(
        "</Types>",
        &format!(
            r#"<Override PartName="/{name}" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.{relationship}+xml"/></Types>"#
        ),
    );
    package.extra.push((name.to_owned(), xml));
    package
}

fn diagnostics(package: &Package) -> (TempDir, Vec<Diagnostic>) {
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math"><w:body>{}<w:sectPr><w:headerReference w:type="default" r:id="rHeader"/></w:sectPr></w:body></w:document>"#,
        package.body
    );
    let temp = tempfile::tempdir().expect("fixture directory");
    let path: PathBuf = temp.path().join("reasons.docx");
    let mut zip = ZipWriter::new(File::create(&path).expect("create DOCX fixture"));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let parts = [
        ("[Content_Types].xml", package.content_types.as_str()),
        ("_rels/.rels", ROOT_RELS),
        ("word/document.xml", document.as_str()),
        ("word/_rels/document.xml.rels", package.rels.as_str()),
        ("word/header1.xml", package.header.as_str()),
        ("word/footer1.xml", FOOTER),
        ("docProps/core.xml", CORE_PROPERTIES),
    ];
    for (name, xml) in parts.into_iter().chain(
        package
            .extra
            .iter()
            .map(|(name, xml)| (name.as_str(), xml.as_str())),
    ) {
        zip.start_file(name, options).expect("start DOCX part");
        zip.write_all(xml.as_bytes()).expect("write DOCX part");
    }
    zip.start_file("word/media/image1.png", options)
        .expect("start DOCX image");
    zip.write_all(IMAGE_BYTES).expect("write DOCX image");
    zip.finish().expect("finish DOCX fixture");
    let report = read_docx(&path).expect("DOCX imports");
    (temp, report.document.diagnostics)
}

fn notes(kind: &str, body: &str) -> String {
    format!(
        r#"<w:{kind}s xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:{kind} w:id="2">{body}</w:{kind}></w:{kind}s>"#
    )
}

fn note_reference(kind: &str, id: u32) -> String {
    format!(r#"<w:r><w:{kind}Reference w:id="{id}"/></w:r>"#)
}

fn list_package() -> Package {
    let package = with_part(
        package(
            r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="999"/></w:numPr></w:pPr><w:r><w:t>item</w:t></w:r></w:p>"#,
        ),
        "word/styles.xml",
        "styles",
        LIST_STYLES.to_owned(),
    );
    with_part(
        package,
        "word/numbering.xml",
        "numbering",
        LIST_NUMBERING.to_owned(),
    )
}

fn corpus() -> Vec<Package> {
    let mut corpus = vec![
        package(
            r#"<w:p><w:r><w:rPr><w:vertAlign w:val="superscript"/><w:strike/></w:rPr><w:t>x</w:t></w:r></w:p>
<w:p><w:r><w:rPr><w:vanish/></w:rPr><w:t>hidden</w:t></w:r></w:p>
<w:p><w:r><w:ruby><w:rt><w:r><w:t>guide</w:t></w:r></w:rt><w:rubyBase><w:r><w:t>base</w:t></w:r></w:rubyBase></w:ruby></w:r></w:p>
<w:p><w:r><w:t>s</w:t><w:sym w:font="MS Gothic" w:char="D800"/></w:r></w:p>
<w:p><w:r><w:rPr><w:rFonts w:ascii="Symbol" w:hAnsi="Symbol"/></w:rPr><w:t>m</w:t></w:r></w:p>
<w:p><m:oMath><m:r><m:t>x</m:t></m:r></m:oMath></w:p>
<w:p><w:ins w:id="1" w:author="A"><w:r><w:t>in</w:t></w:r></w:ins></w:p>
<w:p><w:bdo w:val="rtl"><w:r><w:t>b</w:t></w:r></w:bdo></w:p>
<w:p><w:hyperlink w:anchor="top"><w:hyperlinkFuture/><w:r><w:t>link</w:t></w:r></w:hyperlink></w:p>
<w:p><w:r><w:drawing><wp:inline><wp:docPr id="1" name="Picture 1"/><a:graphic><a:graphicData><a:blip r:embed="rImage"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>
<w:p><w:r><w:drawing><wp:inline><wp:docPr id="2" name="Empty"/></wp:inline></w:drawing></w:r></w:p>"#,
        ),
        package(
            r#"<w:p><w:hyperlink r:id="rScript"><w:r><w:t>bad</w:t></w:r></w:hyperlink></w:p>
<w:p><w:fldSimple w:instr="HYPERLINK foo &quot;bar"><w:r><w:t>field</w:t></w:r></w:fldSimple></w:p>"#,
        ),
        package(
            r#"<w:tbl><w:tr><w:tc><w:p><w:r><w:t>a</w:t></w:r></w:p><w:tbl><w:tr><w:tc><w:p/></w:tc></w:tr></w:tbl></w:tc></w:tr></w:tbl>
<w:tbl><w:tr></w:tr></w:tbl>
<w:tbl><w:tr><w:tc><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>b</w:t></w:r></w:p></w:tc></w:tr><w:tr><w:tc><w:p><w:r><w:t>c</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        ),
    ];
    corpus.push(package(&format!(
        r#"<w:tbl><w:tr><w:tc><w:p>{PAGE_BREAK}</w:p></w:tc><w:tc><w:tcPr/></w:tc></w:tr></w:tbl>"#
    )));
    corpus.push(list_package());
    let mut header = package("<w:p><w:r><w:t>body</w:t></w:r></w:p>");
    header.header = format!(
        "{HEADER_OPEN}<w:p>{PAGE_BREAK}</w:p><w:tbl><w:tr><w:tc><w:p/></w:tc></w:tr></w:tbl></w:hdr>"
    );
    corpus.push(header);
    corpus.push(with_part(
        package(&format!(
            "<w:p>{}</w:p>",
            note_reference("footnote", 2) + &note_reference("endnote", 7)
        )),
        "word/footnotes.xml",
        "footnotes",
        notes("footnote", &format!("<w:p>{PAGE_BREAK}</w:p>")),
    ));
    corpus.push(package(&format!(
        "<w:p>{}</w:p>",
        note_reference("footnote", 9) + &note_reference("endnote", 9)
    )));
    corpus
}

#[test]
fn every_docx_reason_id_is_reached_with_locale_text_matching_the_english_diagnostic() {
    let mut seen = BTreeSet::new();
    for package in corpus() {
        let (_temp, diagnostics) = diagnostics(&package);
        assert_reasons(&diagnostics, &mut seen);
    }
    let expected: BTreeSet<String> = diagnostic_reason_ids()
        .into_iter()
        .filter(|id| id.starts_with("docx-"))
        .map(str::to_owned)
        .collect();
    assert_eq!(
        seen.intersection(&expected).count(),
        expected.len(),
        "missing: {:?}",
        expected.difference(&seen).collect::<Vec<_>>()
    );
}
