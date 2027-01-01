use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use iqleb_core::rich_content::{
    read_markdown, verify_docx_structure, write_docx, Document, DocumentBlock, EmbeddedMedia,
    Image, MediaId, Paragraph, Run,
};
use iqleb_core::{
    convert_on_existing, ConversionCancellation, ConvertOptions, OnExisting, OutputFormat,
};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

const PIXEL_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0,
    0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

const MARKDOWN: &str = "# Title\n\nalpha & <beta>\n\n- one\n- two\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n[link](https://example.com) tail\n\nمرحبا بالعالم\n\nlast paragraph\n";

struct Fixture {
    _directory: tempfile::TempDir,
    document: Document,
    path: PathBuf,
}

fn staged(document: Document) -> Fixture {
    let directory = tempfile::tempdir().expect("test directory");
    let path = directory.path().join("out.docx");
    write_docx(&document, &path).expect("write fixture");
    Fixture {
        _directory: directory,
        document,
        path,
    }
}

fn markdown_fixture() -> Fixture {
    staged(read_markdown(MARKDOWN).expect("read markdown").document)
}

fn image_fixture(bytes: &[u8]) -> Fixture {
    let mut document = Document::default();
    document.media.insert(
        MediaId("m1".to_owned()),
        EmbeddedMedia {
            media_type: "image/png".to_owned(),
            bytes: bytes.to_vec(),
        },
    );
    let mut section = iqleb_core::rich_content::DocumentSection::default();
    section.blocks.push(DocumentBlock::Paragraph(Paragraph {
        runs: vec![Run {
            text: "before".to_owned(),
            ..Run::default()
        }],
        ..Paragraph::default()
    }));
    section.blocks.push(DocumentBlock::Image(Image {
        media: MediaId("m1".to_owned()),
        alt_text: Some("pixel".to_owned()),
        description: None,
        size: Some(iqleb_core::rich_content::CanvasSize {
            width_emu: 914_400,
            height_emu: 914_400,
        }),
        flip_horizontal: false,
        flip_vertical: false,
        rotation_degrees: 0,
    }));
    document.sections.push(section);
    staged(document)
}

fn entries(path: &Path) -> Vec<(String, Vec<u8>)> {
    let mut archive = ZipArchive::new(fs::File::open(path).expect("open")).expect("zip");
    (0..archive.len())
        .map(|index| {
            let mut file = archive.by_index(index).expect("entry");
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes).expect("read entry");
            (file.name().expect("entry name").into_owned(), bytes)
        })
        .collect()
}

fn rewrite(path: &Path, change: impl FnOnce(&mut Vec<(String, Vec<u8>)>)) {
    let mut parts = entries(path);
    change(&mut parts);
    let mut zip = ZipWriter::new(fs::File::create(path).expect("create"));
    for (name, bytes) in parts {
        zip.start_file(name, SimpleFileOptions::default())
            .expect("start");
        zip.write_all(&bytes).expect("write");
    }
    zip.finish().expect("finish");
}

fn edit_part(path: &Path, name: &str, edit: impl FnOnce(String) -> String) {
    rewrite(path, |parts| {
        let part = parts
            .iter_mut()
            .find(|(candidate, _)| candidate == name)
            .expect("part exists");
        part.1 = edit(String::from_utf8(part.1.clone()).expect("utf8")).into_bytes();
    });
}

fn refusal(fixture: &Fixture) -> String {
    let error = verify_docx_structure(&fixture.document, &fixture.path)
        .expect_err("a damaged package must fail verification");
    error.to_string()
}

#[test]
fn a_valid_markdown_package_passes() {
    let fixture = markdown_fixture();
    verify_docx_structure(&fixture.document, &fixture.path).expect("valid package verifies");
}

#[test]
fn a_valid_package_with_an_image_passes() {
    let fixture = image_fixture(PIXEL_PNG);
    verify_docx_structure(&fixture.document, &fixture.path).expect("valid package verifies");
}

#[test]
fn a_dropped_paragraph_fails() {
    let fixture = markdown_fixture();
    edit_part(&fixture.path, "word/document.xml", |xml| {
        let start = xml
            .find("<w:p><w:r><w:t>last paragraph")
            .expect("last paragraph");
        let end = start + xml[start..].find("</w:p>").expect("end") + "</w:p>".len();
        format!("{}{}", &xml[..start], &xml[end..])
    });
    assert!(refusal(&fixture).contains("text"));
}

#[test]
fn reordered_paragraphs_fail() {
    let fixture = markdown_fixture();
    edit_part(&fixture.path, "word/document.xml", |xml| {
        xml.replace("last paragraph", "@@")
            .replace("Title", "last paragraph")
            .replace("@@", "Title")
    });
    assert!(refusal(&fixture).contains("text"));
}

#[test]
fn altered_text_fails() {
    let fixture = markdown_fixture();
    edit_part(&fixture.path, "word/document.xml", |xml| {
        xml.replace("مرحبا بالعالم", "مرحبا بالعالَم")
    });
    assert!(refusal(&fixture).contains("text"));
}

#[test]
fn a_missing_image_part_fails_as_a_dangling_relationship() {
    let fixture = image_fixture(PIXEL_PNG);
    rewrite(&fixture.path, |parts| {
        parts.retain(|(name, _)| !name.starts_with("word/media/"));
    });
    assert!(refusal(&fixture).contains("relationship"));
}

#[test]
fn a_body_reference_to_an_unknown_relationship_fails() {
    let fixture = image_fixture(PIXEL_PNG);
    edit_part(&fixture.path, "word/document.xml", |xml| {
        xml.replace("r:embed=\"", "r:embed=\"missing")
    });
    assert!(refusal(&fixture).contains("relationship"));
}

#[test]
fn an_undecodable_image_part_fails() {
    let fixture = image_fixture(PIXEL_PNG);
    rewrite(&fixture.path, |parts| {
        for (name, bytes) in parts.iter_mut() {
            if name.starts_with("word/media/") {
                for byte in bytes.iter_mut().skip(41).take(8) {
                    *byte ^= 0xFF;
                }
            }
        }
    });
    assert!(refusal(&fixture).contains("image"));
}

#[test]
fn a_part_without_a_content_type_fails() {
    let fixture = image_fixture(PIXEL_PNG);
    edit_part(&fixture.path, "[Content_Types].xml", |xml| {
        xml.replace("Extension=\"png\"", "Extension=\"gif\"")
    });
    assert!(refusal(&fixture).contains("content type"));
}

#[test]
fn a_package_that_is_not_a_zip_fails() {
    let fixture = markdown_fixture();
    fs::write(&fixture.path, b"not a zip").expect("overwrite");
    assert!(refusal(&fixture).contains("package"));
}

#[test]
fn verification_marks_the_report_and_leaves_the_output_bytes_unchanged() {
    let directory = tempfile::tempdir().expect("test directory");
    let input = directory.path().join("in.md");
    fs::write(&input, MARKDOWN).expect("write input");
    let convert = |name: &str, verify_structure: bool| {
        let output = directory.path().join(name);
        let options = ConvertOptions {
            to: OutputFormat::Docx,
            verify_structure,
            ..ConvertOptions::default()
        };
        let report = convert_on_existing(
            &input,
            &output,
            &options,
            OnExisting::Replace,
            &ConversionCancellation::new(),
            |_| {},
        )
        .expect("convert");
        (report, fs::read(&output).expect("read output"))
    };
    let (plain_report, plain_bytes) = convert("plain.docx", false);
    let (verified_report, verified_bytes) = convert("verified.docx", true);
    assert_eq!(plain_report.verification, None);
    assert_eq!(verified_report.verification, Some("structural"));
    assert_eq!(plain_bytes, verified_bytes);
}
