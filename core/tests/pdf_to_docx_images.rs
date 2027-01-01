use crate::common;

use std::fs;
use std::io::Cursor;
use std::path::PathBuf;

use common::assert_picture_properties_match_drawings;
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use iqleb_core::rich_content::{pdf_to_docx, read_docx, DiagnosticAction, DocumentBlock};
use iqleb_core::ConversionCancellation;
use tempfile::TempDir;

use super::pdf_to_docx_support::{
    attribute_of, document_xml_of_docx, fixture, image_xobject, output, pdf_from_objects, stream,
    text, valid_jpeg, write_jpeg_pdf, write_sized_jpeg_pdf, write_text_pdf,
};

fn write_picture_pdf(directory: &TempDir, name: &str, pages: usize, per_page: usize) -> PathBuf {
    let path = output(directory, name);
    let step = 700.0 / per_page as f64;
    let content = (0..per_page)
        .map(|index| {
            format!(
                "q 10 0 0 {:.4} 72 {:.4} cm /Im1 Do Q",
                step / 2.0,
                750.0 - index as f64 * step
            )
        })
        .collect::<Vec<_>>()
        .join(" ");
    let kids = (0..pages)
        .map(|index| format!("{} 0 R", 3 + index))
        .collect::<Vec<_>>()
        .join(" ");
    let mut objects = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        format!("<< /Type /Pages /Kids [{kids}] /Count {pages} >>").into_bytes(),
    ];
    objects.extend((0..pages).map(|_| {
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /XObject << /Im1 {} 0 R >> >> /Contents {} 0 R >>",
            4 + pages,
            3 + pages
        )
        .into_bytes()
    }));
    objects.push(stream(&content).into_bytes());
    objects.push(image_xobject("/DCTDecode", &valid_jpeg()));
    fs::write(&path, pdf_from_objects("1.7", &objects)).expect("write picture PDF fixture");
    path
}

fn write_distinct_picture_pdf(directory: &TempDir, name: &str, count: usize) -> PathBuf {
    let path = output(directory, name);
    let step = 700.0 / count as f64;
    let xobjects = (0..count)
        .map(|index| format!("/Im{index} {} 0 R", 5 + index))
        .collect::<Vec<_>>()
        .join(" ");
    let content = (0..count)
        .map(|index| {
            format!(
                "q 10 0 0 {:.4} 72 {:.4} cm /Im{index} Do Q",
                step / 2.0,
                750.0 - index as f64 * step
            )
        })
        .collect::<Vec<_>>()
        .join(" ");
    let mut objects = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /XObject << {xobjects} >> >> /Contents 4 0 R >>").into_bytes(),
        stream(&content).into_bytes(),
    ];
    for index in 0..count {
        let image = DynamicImage::ImageRgb8(RgbImage::from_pixel(
            1,
            1,
            Rgb([(index % 256) as u8, (index / 256 % 256) as u8, 7]),
        ));
        let mut jpeg = Cursor::new(Vec::new());
        image
            .write_to(&mut jpeg, ImageFormat::Jpeg)
            .expect("encode JPEG");
        objects.push(image_xobject("/DCTDecode", &jpeg.into_inner()));
    }
    fs::write(&path, pdf_from_objects("1.7", &objects))
        .expect("write distinct picture PDF fixture");
    path
}

#[test]
fn pdf_picture_properties_match_their_drawings() {
    let directory = tempfile::tempdir().expect("fixture directory");
    for (source, pictures, fallback_pages) in [
        (write_jpeg_pdf(&directory, "inline-image.pdf", false), 1, 0),
        (write_jpeg_pdf(&directory, "fallback.pdf", true), 1, 1),
        (fixture("contents-graphics-state-scalar.pdf"), 3, 0),
    ] {
        let destination = output(&directory, "pictures.docx");
        let report = pdf_to_docx(&source, &destination, &ConversionCancellation::new())
            .expect("PDF with pictures converts");
        assert_eq!(report.fallback_pages, fallback_pages);
        assert_picture_properties_match_drawings(&destination, pictures);
    }
}

#[test]
fn pictures_beyond_the_docx_xml_event_limit_refuse_at_reflow() {
    let directory = tempfile::tempdir().unwrap();
    let source = write_picture_pdf(&directory, "pictures.pdf", 2, 14_500);
    let destination = output(&directory, "pictures.docx");
    let error = pdf_to_docx(&source, &destination, &ConversionCancellation::new())
        .expect_err("pictures beyond the DOCX XML event limit must refuse");
    assert_eq!(
        (error.kind(), error.stage()),
        ("limit-exceeded", "reflow"),
        "{error}"
    );
    assert!(
        error.to_string().contains("reflowed document XML events"),
        "{error}"
    );
    assert!(!destination.exists());
}

#[test]
fn distinct_pictures_beyond_the_relationship_limit_refuse_at_reflow() {
    let directory = tempfile::tempdir().unwrap();
    let source = write_distinct_picture_pdf(&directory, "distinct.pdf", 4_096);
    let destination = output(&directory, "distinct.docx");
    let error = pdf_to_docx(&source, &destination, &ConversionCancellation::new())
        .expect_err("pictures beyond the relationship limit must refuse");
    assert_eq!(
        (error.kind(), error.stage()),
        ("limit-exceeded", "reflow"),
        "{error}"
    );
    assert!(
        error
            .to_string()
            .contains("reflowed document relationships"),
        "{error}"
    );
    assert!(!destination.exists());
}

#[test]
fn distinct_pictures_within_the_relationship_limit_convert() {
    let directory = tempfile::tempdir().unwrap();
    let source = write_distinct_picture_pdf(&directory, "distinct.pdf", 4_095);
    let destination = output(&directory, "distinct.docx");
    pdf_to_docx(&source, &destination, &ConversionCancellation::new())
        .expect("pictures within the relationship limit convert");
    assert!(destination.exists());
}

fn write_indirect_xobject_pdf(directory: &TempDir, name: &str, xobject_first: bool) -> PathBuf {
    let path = output(directory, name);
    let image = valid_jpeg();
    let content = "BT /F1 12 Tf 72 720 Td (Hello World) Tj ET q 200 0 0 200 72 500 cm /Im1 Do Q";
    let resources = if xobject_first {
        "<< /XObject 7 0 R /Font << /F1 5 0 R >> >>"
    } else {
        "<< /Font << /F1 5 0 R >> /XObject 7 0 R >>"
    };
    let mut bytes = format!(
        "%PDF-1.4\n\
1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources {resources} /Contents 4 0 R >>\nendobj\n\
4 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n\
5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n\
7 0 obj\n<< /Im1 6 0 R >>\nendobj\n\
6 0 obj\n<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
        content.len(),
        image.len(),
    )
    .into_bytes();
    bytes.extend_from_slice(&image);
    bytes.extend_from_slice(b"\nendstream\nendobj\ntrailer << /Root 1 0 R >>\n%%EOF\n");
    fs::write(&path, bytes).expect("write indirect XObject PDF fixture");
    path
}

#[test]
fn indirect_xobject_resource_dictionary_converts_like_a_direct_one() {
    let directory = tempfile::tempdir().expect("fixture directory");
    for (name, xobject_first) in [("after-font.pdf", false), ("before-font.pdf", true)] {
        let source = write_indirect_xobject_pdf(&directory, name, xobject_first);
        let destination = output(&directory, &format!("{name}.docx"));
        pdf_to_docx(&source, &destination, &ConversionCancellation::new())
            .expect("indirect XObject dictionary converts");
        let document = read_docx(&destination)
            .expect("indirect XObject DOCX reopens")
            .document;
        assert_eq!(text(&document.sections[0].blocks[0]), "Hello World");
        let image = match &document.sections[0].blocks[1] {
            DocumentBlock::Image(image) => image,
            other => panic!("expected editable inline image, found {other:?}"),
        };
        assert_eq!(document.media[&image.media].bytes, valid_jpeg());
    }
}

#[test]
fn a_pdf_picture_wider_than_the_page_is_scaled_to_the_text_width() {
    let directory = tempfile::tempdir().expect("fixture directory");
    let source = write_sized_jpeg_pdf(
        &directory,
        "wide.pdf",
        "0 0 612 792",
        "q 900 0 0 100 0 600 cm /Im1 Do Q",
    );
    let converted = output(&directory, "wide.docx");
    pdf_to_docx(&source, &converted, &ConversionCancellation::new()).expect("wide PDF converts");
    let xml = document_xml_of_docx(&converted);
    assert_eq!(attribute_of(&xml, "w:pgSz", "w:w"), 12240);
    assert_eq!(attribute_of(&xml, "wp:extent", "cx"), 5_943_600);
    assert_eq!(attribute_of(&xml, "wp:extent", "cy"), 660_400);
    assert_eq!(attribute_of(&xml, "a:ext", "cx"), 5_943_600);
    assert_eq!(attribute_of(&xml, "a:ext", "cy"), 660_400);
}

#[test]
fn a_jpeg_inline_image_is_embedded_and_other_inline_images_are_omitted_with_a_warning() {
    let directory = tempfile::tempdir().expect("fixture directory");
    let jpeg = valid_jpeg();
    let mut content = b"BT /F1 12 Tf 72 720 Td (Caption) Tj ET\nq 100 0 0 100 72 500 cm\nBI /W 1 /H 1 /BPC 8 /CS /RGB /F /DCT ID\n".to_vec();
    content.extend_from_slice(&jpeg);
    content.extend_from_slice(
        b"\nEI\nQ\nq 50 0 0 50 72 300 cm\nBI /W 2 /H 2 /BPC 8 /CS /G ID\n\x01\x02\x03\x04\nEI\nQ\n",
    );
    let source = write_text_pdf(&directory, "inline.pdf", &content);
    let destination = output(&directory, "inline.docx");
    let report = pdf_to_docx(&source, &destination, &ConversionCancellation::new())
        .expect("inline images convert");
    let document = read_docx(&destination).expect("DOCX reopens").document;
    assert_eq!(text(&document.sections[0].blocks[0]), "Caption");
    let image = match &document.sections[0].blocks[1] {
        DocumentBlock::Image(image) => image,
        other => panic!("expected the inline JPEG, found {other:?}"),
    };
    assert_eq!(document.media[&image.media].bytes, jpeg);
    assert_eq!(document.media.len(), 1);
    let omitted = report
        .diagnostics
        .iter()
        .filter(|diagnostic| {
            diagnostic.construct == "inline image"
                && diagnostic.action == DiagnosticAction::Omitted
                && diagnostic.location.page == Some(1)
        })
        .count();
    assert_eq!(omitted, 1);
}

#[test]
fn a_jpeg_inline_image_after_a_crlf_following_id_is_embedded_without_the_line_feed() {
    let directory = tempfile::tempdir().expect("fixture directory");
    let jpeg = valid_jpeg();
    for length in [false, true] {
        let mut content = b"q 100 0 0 100 72 500 cm\nBI /W 1 /H 1 /BPC 8 /CS /RGB /F /DCT".to_vec();
        if length {
            content.extend_from_slice(format!(" /L {}", jpeg.len()).as_bytes());
        }
        content.extend_from_slice(b" ID\r\n");
        content.extend_from_slice(&jpeg);
        content.extend_from_slice(b"\nEI\nQ\nBT /F1 12 Tf 72 400 Td (Caption) Tj ET\n");
        let source = write_text_pdf(&directory, "crlf.pdf", &content);
        let destination = output(&directory, "crlf.docx");
        pdf_to_docx(&source, &destination, &ConversionCancellation::new())
            .expect("CRLF inline JPEG converts");
        let document = read_docx(&destination).expect("DOCX reopens").document;
        assert_eq!(document.media.len(), 1, "{length}");
        assert_eq!(
            document.media.values().next().unwrap().bytes,
            jpeg,
            "{length}"
        );
    }
}

fn picture_transforms(directory: &TempDir, content: &str) -> Vec<String> {
    let source = write_sized_jpeg_pdf(directory, "mirrored.pdf", "0 0 612 792", content);
    let destination = output(directory, "mirrored.docx");
    pdf_to_docx(&source, &destination, &ConversionCancellation::new())
        .expect("mirrored image converts");
    let xml = document_xml_of_docx(&destination);
    xml.split("<a:xfrm")
        .skip(1)
        .map(|part| part[..part.find('>').unwrap()].to_owned())
        .collect()
}

#[test]
fn mirrored_and_flipped_images_carry_flip_attributes_into_the_docx() {
    let directory = tempfile::tempdir().unwrap();
    for (content, expected) in [
        ("q -100 0 0 100 172 500 cm /Im1 Do Q", " flipH=\"1\""),
        ("q 100 0 0 -100 72 600 cm /Im1 Do Q", " flipV=\"1\""),
        (
            "q -100 0 0 -100 172 600 cm /Im1 Do Q",
            " flipH=\"1\" flipV=\"1\"",
        ),
        ("q 100 0 0 100 72 500 cm /Im1 Do Q", ""),
        (
            "q -1 0 0 1 500 0 cm q -100 0 0 100 400 500 cm /Im1 Do Q Q",
            "",
        ),
        (
            "q 1 0 0 -1 0 792 cm q 100 0 0 -100 72 292 cm /Im1 Do Q Q",
            "",
        ),
    ] {
        assert_eq!(
            picture_transforms(&directory, content),
            [expected],
            "{content}"
        );
    }
}

#[test]
fn flip_free_pdf_images_keep_the_bare_transform() {
    let directory = tempfile::tempdir().unwrap();
    let source = write_jpeg_pdf(&directory, "plain.pdf", false);
    let destination = output(&directory, "plain.docx");
    pdf_to_docx(&source, &destination, &ConversionCancellation::new()).unwrap();
    let xml = document_xml_of_docx(&destination);
    assert!(xml.contains("<a:xfrm><a:off"));
    assert!(!xml.contains("flip"));
}

fn body_order(directory: &TempDir, content: &str, media_box: &str) -> Vec<String> {
    let source = write_sized_jpeg_pdf(directory, "placement.pdf", media_box, content);
    let destination = output(directory, "placement.docx");
    pdf_to_docx(&source, &destination, &ConversionCancellation::new())
        .expect("placement page converts");
    let xml = document_xml_of_docx(&destination);
    xml.split("<w:p>")
        .skip(1)
        .map(
            |paragraph| match paragraph.split("<wp:extent cx=\"").nth(1) {
                Some(rest) => format!("drawing {}", &rest[..rest.find('"').unwrap()]),
                None => paragraph
                    .split("<w:t")
                    .skip(1)
                    .filter_map(|part| part.split_once('>')?.1.split_once("</w:t>"))
                    .map(|(text, _)| text)
                    .collect(),
            },
        )
        .collect()
}

#[test]
fn a_figure_between_a_caption_and_a_paragraph_keeps_its_place_in_the_docx() {
    let directory = tempfile::tempdir().unwrap();
    let content = "q 200 0 0 150 72 560 cm /Im1 Do Q BT /F1 12 Tf 72 740 Td (Caption above the image) Tj ET BT /F1 12 Tf 72 540 Td (Text below the image) Tj ET";
    assert_eq!(
        body_order(&directory, content, "0 0 612 792"),
        [
            "Caption above the image",
            "drawing 2540000",
            "Text below the image"
        ]
    );
}

#[test]
fn a_letterhead_picture_comes_before_all_text_in_the_docx() {
    let directory = tempfile::tempdir().unwrap();
    let content = "BT /F1 12 Tf 72 600 Td (Body) Tj ET q 100 0 0 50 72 700 cm /Im1 Do Q";
    assert_eq!(
        body_order(&directory, content, "0 0 612 792"),
        ["drawing 1270000", "Body"]
    );
}

#[test]
fn stacked_pictures_painted_bottom_first_are_written_top_first() {
    let directory = tempfile::tempdir().unwrap();
    let content = "q 100 0 0 100 50 20 cm /Im1 Do Q q 60 0 0 60 50 140 cm /Im1 Do Q";
    assert_eq!(
        body_order(&directory, content, "0 0 200 260"),
        ["drawing 762000", "drawing 1270000"]
    );
}

#[test]
fn side_by_side_pictures_painted_right_first_are_written_left_first() {
    let directory = tempfile::tempdir().unwrap();
    let content = "q 100 0 0 100 300 500 cm /Im1 Do Q q 60 0 0 100 72 500 cm /Im1 Do Q";
    assert_eq!(
        body_order(&directory, content, "0 0 612 792"),
        ["drawing 762000", "drawing 1270000"]
    );
}
