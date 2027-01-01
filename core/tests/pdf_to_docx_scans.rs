use std::fs;
use std::path::PathBuf;

use iqleb_core::rich_content::{
    pdf_to_docx, read_docx, DiagnosticAction, DocumentBlock, FidelityImpact,
};
use iqleb_core::ConversionCancellation;
use tempfile::TempDir;

use super::pdf_to_docx_support::{
    attribute_of, document_xml_of_docx, output, text, valid_jpeg, write_jpeg_pdf,
};

#[test]
fn full_page_jpeg_fallback_is_visible_ordered_and_non_editable() {
    let directory = tempfile::tempdir().expect("fixture directory");
    let source = write_jpeg_pdf(&directory, "fallback.pdf", true);
    let destination = output(&directory, "fallback.docx");
    let report = pdf_to_docx(&source, &destination, &ConversionCancellation::new())
        .expect("full-page JPEG fallback converts");

    assert_eq!(report.fallback_pages, 1);
    assert!(report.diagnostics.iter().any(|diagnostic| {
        diagnostic.action == DiagnosticAction::Rasterized
            && diagnostic.fidelity_impact == FidelityImpact::NonEditableFallback
            && diagnostic.location.page == Some(1)
    }));
    let document = read_docx(&destination)
        .expect("DOC-3 reopens fallback output")
        .document;
    assert_eq!(
        text(&document.sections[0].blocks[0]),
        "Page 1 was retained as a non-editable image because it could not be safely reconstructed as editable Word content."
    );
    let image = match &document.sections[0].blocks[1] {
        DocumentBlock::Image(image) => image,
        other => panic!("expected page-image fallback, found {other:?}"),
    };
    assert_eq!(
        image.alt_text.as_deref(),
        Some("Non-editable image fallback for PDF page 1")
    );
    assert_eq!(document.media[&image.media].bytes, valid_jpeg());
}

fn write_rotated_scan_pdf(
    directory: &TempDir,
    name: &str,
    entry: &str,
    inherited: bool,
) -> PathBuf {
    let source = write_jpeg_pdf(directory, name, true);
    let original = fs::read(&source).expect("read PDF");
    let image = valid_jpeg();
    let image_start = original
        .windows(image.len())
        .position(|window| window == image)
        .expect("embedded JPEG");
    let (from, to) = if inherited {
        ("/Count 1", format!("/Count 1 {entry}"))
    } else {
        ("/Contents 4 0 R", format!("/Contents 4 0 R {entry}"))
    };
    let head = String::from_utf8_lossy(&original[..image_start]).replacen(from, &to, 1);
    let mut bytes = head.into_bytes();
    bytes.extend_from_slice(&original[image_start..]);
    fs::write(&source, bytes).expect("write rotated PDF");
    source
}

#[test]
fn full_page_scan_follows_the_page_rotation() {
    let directory = tempfile::tempdir().expect("fixture directory");
    for (entry, inherited, rotation, swapped) in [
        ("/Rotate 0", false, 0, false),
        ("/Rotate 90", false, 5_400_000, true),
        ("/Rotate 180", false, 10_800_000, false),
        ("/Rotate 270", false, 16_200_000, true),
        ("/Rotate -90", false, 16_200_000, true),
        ("/Rotate 450", false, 5_400_000, true),
        ("/Rotate 90", true, 5_400_000, true),
    ] {
        let source = write_rotated_scan_pdf(&directory, "scan.pdf", entry, inherited);
        let destination = output(&directory, "scan.docx");
        pdf_to_docx(&source, &destination, &ConversionCancellation::new())
            .expect("rotated scan converts");
        let xml = document_xml_of_docx(&destination);
        let (page_width, page_height) = (
            attribute_of(&xml, "w:pgSz", "w:w"),
            attribute_of(&xml, "w:pgSz", "w:h"),
        );
        let (extent_width, extent_height) = (
            attribute_of(&xml, "wp:extent", "cx"),
            attribute_of(&xml, "wp:extent", "cy"),
        );
        let (width, height) = (
            attribute_of(&xml, "a:ext", "cx"),
            attribute_of(&xml, "a:ext", "cy"),
        );
        let context = format!("{entry} inherited={inherited}");
        assert_eq!(page_width > page_height, swapped, "{context}");
        assert_eq!((extent_width, extent_height), (width, height), "{context}");
        assert!(width < height, "{context}");
        assert!(
            !swapped || width.max(height) <= (page_height - 2880) * 635,
            "{context}"
        );
        if rotation == 0 {
            assert!(!xml.contains(" rot=\""), "{context}");
        } else {
            assert!(
                xml.contains(&format!("<a:xfrm rot=\"{rotation}\"")),
                "{context}: {xml}"
            );
        }
    }
}

fn write_rotated_scan_pages(directory: &TempDir, name: &str, rotations: &[u32]) -> PathBuf {
    let image = valid_jpeg();
    let mut kids = String::new();
    let mut objects = String::new();
    for (index, rotation) in rotations.iter().enumerate() {
        let page = 10 + 2 * index;
        let content = "q 612 0 0 792 0 0 cm /Im1 Do Q";
        kids.push_str(&format!("{page} 0 R "));
        objects.push_str(&format!(
            "{page} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Rotate {rotation} /Resources << /XObject << /Im1 5 0 R >> >> /Contents {} 0 R >>\nendobj\n{} 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n",
            page + 1,
            page + 1,
            content.len(),
        ));
    }
    let mut bytes = format!(
        "%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [{kids}] /Count {} >>\nendobj\n{objects}5 0 obj\n<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
        rotations.len(),
        image.len(),
    )
    .into_bytes();
    bytes.extend_from_slice(&image);
    bytes.extend_from_slice(b"\nendstream\nendobj\ntrailer << /Root 1 0 R >>\n%%EOF\n");
    let path = output(directory, name);
    fs::write(&path, bytes).expect("write rotated scan pages");
    path
}

fn picture_extents(xml: &str) -> Vec<(i64, i64)> {
    xml.split("<wp:extent ")
        .skip(1)
        .map(|tail| {
            let value = |key: &str| -> i64 {
                let start = tail.find(key).expect("extent attribute") + key.len();
                tail[start..start + tail[start..].find('"').expect("quote")]
                    .parse()
                    .expect("integer")
            };
            (value("cx=\""), value("cy=\""))
        })
        .collect()
}

#[test]
fn rotated_scans_are_scaled_into_the_text_area_of_the_first_page() {
    let directory = tempfile::tempdir().expect("fixture directory");
    for (rotations, expected) in [
        (
            vec![0, 90, 270, 180],
            vec![
                (5_943_600, 7_691_717),
                (4_592_781, 5_943_600),
                (4_592_781, 5_943_600),
                (5_943_600, 7_691_717),
            ],
        ),
        (
            vec![90, 180, 270],
            vec![
                (4_347_440, 5_626_100),
                (4_347_440, 5_626_100),
                (4_347_440, 5_626_100),
            ],
        ),
    ] {
        let source = write_rotated_scan_pages(&directory, "scans.pdf", &rotations);
        let destination = output(&directory, "scans.docx");
        pdf_to_docx(&source, &destination, &ConversionCancellation::new())
            .expect("rotated scan pages convert");
        let xml = document_xml_of_docx(&destination);
        assert_eq!(picture_extents(&xml), expected, "{rotations:?}");
    }
}
