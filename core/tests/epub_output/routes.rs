use std::fs;

use super::support::*;
use crate::common::photo_docx::{write_image_docx, SAMPLE_IMAGES};
use iqleb_core::rich_content::{write_docx, HeadingLevel};
use iqleb_core::{convert, ConvertOptions, ConvertReport, InputFormat, OutputFormat};
use tempfile::TempDir;

fn convert_file(directory: &TempDir, name: &str, bytes: &[u8]) -> (Package, ConvertReport) {
    let input = directory.path().join(name);
    fs::write(&input, bytes).unwrap();
    let output = directory.path().join(format!("{name}.epub"));
    let options = ConvertOptions {
        to: OutputFormat::Epub,
        ..Default::default()
    };
    let report = convert(&input, &output, &options, |_| {}).expect("the document converts to EPUB");
    (Package::open(fs::read(&output).unwrap()), report)
}

#[test]
fn markdown_converts_to_a_navigable_epub() {
    let directory = TempDir::new().unwrap();
    let (mut package, report) = convert_file(
        &directory,
        "book.md",
        b"# First\n\ntext **bold**\n\n## Inner\n\nmore\n\n# Second\n\nend\n",
    );
    assert_eq!(package.chapters().len(), 2);
    let nav = package.text("OEBPS/nav.xhtml");
    assert!(nav.contains(">First<") && nav.contains(">Inner<") && nav.contains(">Second<"));
    assert!(package
        .text("OEBPS/chapter-0001.xhtml")
        .contains("<strong>bold</strong>"));
    assert!(report.output_bytes > 0);
    assert_eq!(
        report.document.unwrap().fidelity,
        iqleb_core::DocumentConversionFidelity::EpubSemanticReadable
    );
}

#[test]
fn plain_text_converts_to_epub_titled_by_the_file_name() {
    let directory = TempDir::new().unwrap();
    let (mut package, _) = convert_file(&directory, "notes.txt", b"one\n\ntwo\n");
    assert!(package
        .text("OEBPS/content.opf")
        .contains("<dc:title>notes</dc:title>"));
}

#[test]
fn docx_converts_to_epub() {
    let directory = TempDir::new().unwrap();
    let path = directory.path().join("source.docx");
    write_docx(
        &document_of(vec![
            heading(HeadingLevel::Level1, "Title"),
            right_to_left("مرحبا"),
        ]),
        &path,
    )
    .unwrap();
    let (mut package, _) = convert_file(&directory, "source.docx", &fs::read(&path).unwrap());
    assert!(package.text("OEBPS/nav.xhtml").contains(">Title<"));
    assert!(package
        .text("OEBPS/chapter-0001.xhtml")
        .contains("dir=\"rtl\">مرحبا</p>"));
}

#[test]
fn repeated_conversions_produce_identical_bytes() {
    let directory = TempDir::new().unwrap();
    let source = b"# T\n\nbody\n";
    let (first, _) = convert_file(&directory, "a.md", source);
    let (second, _) = convert_file(&directory, "a.md", source);
    assert_eq!(first.bytes, second.bytes);
}

#[test]
fn a_cancelled_conversion_leaves_no_output() {
    let directory = TempDir::new().unwrap();
    let input = directory.path().join("a.md");
    fs::write(&input, b"# T\n").unwrap();
    let output = directory.path().join("a.epub");
    let cancellation = iqleb_core::ConversionCancellation::new();
    cancellation.cancel();
    let options = ConvertOptions {
        to: OutputFormat::Epub,
        ..Default::default()
    };
    let error =
        iqleb_core::convert_with_cancellation(&input, &output, &options, &cancellation, |_| {})
            .unwrap_err();
    assert!(
        error.to_string().to_lowercase().contains("cancel"),
        "{error}"
    );
    assert!(!output.exists());
}

#[test]
fn the_registry_lists_exactly_the_epub_routes() {
    for source in [
        InputFormat::Docx,
        InputFormat::Markdown,
        InputFormat::PlainText,
    ] {
        assert!(iqleb_formats::allowed_outputs(source).contains(&OutputFormat::Epub));
    }
    for extension in iqleb_formats::INPUT_EXTENSIONS {
        let format = InputFormat::from_extension(extension).unwrap();
        let listed = iqleb_formats::allowed_outputs(format).contains(&OutputFormat::Epub);
        let expected = matches!(
            format,
            InputFormat::Pdf | InputFormat::Docx | InputFormat::Markdown
        );
        assert_eq!(listed, expected, ".{extension}");
    }
    assert_eq!(
        OutputFormat::from_extension("epub"),
        Some(OutputFormat::Epub)
    );
}

#[test]
fn docx_images_keep_their_bytes_in_epub() {
    let directory = TempDir::new().unwrap();
    let fixture = write_image_docx(
        &directory.path().join("fixture.docx"),
        "Images",
        &SAMPLE_IMAGES,
    );
    let (mut package, _) = convert_file(&directory, "images.docx", &fs::read(fixture).unwrap());
    let opf = package.text("OEBPS/content.opf");
    let expected = [
        ("image-0001.png", "image/png"),
        ("image-0002.jpg", "image/jpeg"),
        ("image-0003.gif", "image/gif"),
    ];
    for ((entry, media_type), (_, bytes)) in expected.into_iter().zip(SAMPLE_IMAGES) {
        assert_eq!(
            package.read(&format!("OEBPS/images/{entry}")),
            bytes,
            "{entry}"
        );
        assert!(
            opf.contains(&format!(
                "href=\"images/{entry}\" media-type=\"{media_type}\""
            )),
            "{opf}"
        );
    }
}

#[test]
fn an_empty_docx_image_part_is_omitted_from_epub_with_a_note() {
    let directory = TempDir::new().unwrap();
    let fixture = write_image_docx(
        &directory.path().join("fixture.docx"),
        "Images",
        &[("blank.png", b""), SAMPLE_IMAGES[0]],
    );
    let (mut package, report) =
        convert_file(&directory, "images.docx", &fs::read(fixture).unwrap());
    let images: Vec<_> = package
        .names
        .iter()
        .filter(|name| name.contains("/images/"))
        .cloned()
        .collect();
    assert_eq!(images, ["OEBPS/images/image-0001.png"]);
    assert_eq!(package.read(&images[0]), SAMPLE_IMAGES[0].1);
    assert!(package
        .text("OEBPS/chapter-0001.xhtml")
        .contains("[image omitted: Photo 0]"));
    assert!(report
        .document
        .unwrap()
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.construct == "empty image"
            && diagnostic.message.contains("no bytes")));
}

#[test]
fn a_docx_image_part_that_is_not_its_declared_type_is_omitted_from_epub_with_a_note() {
    let directory = TempDir::new().unwrap();
    let fixture = write_image_docx(
        &directory.path().join("fixture.docx"),
        "Images",
        &[
            ("bad.png", &[0x5a; 500]),
            ("swapped.jpg", SAMPLE_IMAGES[0].1),
            SAMPLE_IMAGES[2],
        ],
    );
    let (mut package, report) =
        convert_file(&directory, "images.docx", &fs::read(fixture).unwrap());
    let images: Vec<_> = package
        .names
        .iter()
        .filter(|name| name.contains("/images/"))
        .cloned()
        .collect();
    assert_eq!(images, ["OEBPS/images/image-0001.gif"]);
    let chapter = package.text("OEBPS/chapter-0001.xhtml");
    assert!(chapter.contains("[image omitted: Photo 0]"), "{chapter}");
    assert!(chapter.contains("[image omitted: Photo 1]"), "{chapter}");
    let diagnostics = report.document.unwrap().diagnostics;
    let damaged = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.construct == "damaged image")
        .expect("a damaged image diagnostic");
    let reason = damaged.reason.as_ref().unwrap();
    assert_eq!(reason.id, "epub-write-image-mismatched");
    assert_eq!(
        reason.params.get("count"),
        Some(&iqleb_core::rich_content::ReasonParam::Number(2))
    );
}

#[test]
fn a_missing_docx_image_part_refuses_the_epub() {
    let directory = TempDir::new().unwrap();
    let fixture = write_image_docx(
        &directory.path().join("fixture.docx"),
        "Images",
        &SAMPLE_IMAGES[..1],
    );
    let mut archive = zip::ZipArchive::new(fs::File::open(fixture).unwrap()).unwrap();
    let input = directory.path().join("missing.docx");
    let mut cut = zip::ZipWriter::new(fs::File::create(&input).unwrap());
    for index in 0..archive.len() {
        let entry = archive.by_index(index).unwrap();
        if !entry.name().unwrap().starts_with("word/media/") {
            cut.raw_copy_file(entry).unwrap();
        }
    }
    cut.finish().unwrap();
    let output = directory.path().join("missing.epub");
    let options = ConvertOptions {
        to: OutputFormat::Epub,
        ..Default::default()
    };
    let error = convert(&input, &output, &options, |_| {}).expect_err("a missing image part");
    assert_eq!(error.kind(), "document-refused");
    assert!(!output.exists());
}
