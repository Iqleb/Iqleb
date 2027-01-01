use super::test_support::*;
use super::*;

fn ceiling_pdf(pages: usize, contents: &[&str], level: DocumentLevel) -> Vec<u8> {
    let mut objects = vec![String::new(), String::new()];
    let mut kids = Vec::new();
    let extra = 3 + 2 * pages + usize::from(!matches!(level, DocumentLevel::Attachment));
    for index in 0..pages {
        let mut page = String::new();
        if index == 0 {
            match level {
                DocumentLevel::InlineImage => {
                    objects.push(
                        "<< /Length 40 >>\nstream\nBI /W 1 /H 1 /CS /G /BPC 8 ID x EI\nendstream"
                            .to_owned(),
                    );
                    page = format!(" /Contents {} 0 R", objects.len());
                }
                DocumentLevel::HiddenLayer => {
                    objects.push(
                        "<< /Length 60 >>\nstream\n/OC /MC0 BDC BT /F1 12 Tf ET EMC\nendstream"
                            .to_owned(),
                    );
                    page = format!(
                        " /Contents {} 0 R /Resources << /Properties << /MC0 {extra} 0 R >> >>",
                        objects.len()
                    );
                }
                DocumentLevel::Attachment => {}
            }
        }
        objects.push(format!(
            "<< /Type /Annot /Subtype /FreeText /Rect [10 10 200 40] /Contents ({}) >>",
            contents[index % contents.len()]
        ));
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300]{page} /Annots [{} 0 R] >>",
            objects.len()
        ));
        kids.push(format!("{} 0 R", objects.len()));
    }
    let catalog = match level {
        DocumentLevel::HiddenLayer => {
            format!(" /OCProperties << /OCGs [{extra} 0 R] /D << /OFF [{extra} 0 R] >> >>")
        }
        _ => String::new(),
    };
    objects[0] = format!("<< /Type /Catalog /Pages 2 0 R{catalog} >>");
    objects[1] = format!(
        "<< /Type /Pages /Count {pages} /Kids [{}] >>",
        kids.join(" ")
    );
    objects.push(match level {
        DocumentLevel::HiddenLayer => "<< /Type /OCG /Name (L) >>".to_owned(),
        DocumentLevel::Attachment => {
            "<< /Type /Filespec /F (a.txt) /EF << /F 1 0 R >> >>".to_owned()
        }
        DocumentLevel::InlineImage => "<< >>".to_owned(),
    });
    assert_eq!(objects.len(), extra);
    numbered_pdf(&objects)
}

fn ceiling_diagnostics(pages: usize, contents: &[&str], level: DocumentLevel) -> Vec<Diagnostic> {
    parse_pdf(
        &ceiling_pdf(pages, contents, level),
        &ProcessingLimits::default(),
        &WorkControl::default(),
    )
    .unwrap_or_else(|error| panic!("{pages} pages: {error}"))
    .document
    .diagnostics
}

#[test]
fn a_document_level_diagnostic_never_refuses_a_page_warning_only_pdf() {
    for (level, construct) in [
        (DocumentLevel::InlineImage, "inline image"),
        (DocumentLevel::HiddenLayer, "optional content"),
        (DocumentLevel::Attachment, "embedded file attachment"),
    ] {
        for pages in [1_022, 1_023, 1_024, 1_025, 1_026] {
            let diagnostics = ceiling_diagnostics(pages, &["A\\001B note"], level);
            assert!(diagnostics.len() <= MAX_DIAGNOSTICS);
            assert_eq!(
                diagnostics
                    .iter()
                    .filter(|diagnostic| diagnostic.construct == construct)
                    .count(),
                1,
                "{construct} {pages}"
            );
            let control: Vec<_> = diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.construct == "control character U+0001")
                .collect();
            if pages >= 1_024 {
                assert_eq!(control.len(), 1, "{construct} {pages}");
                assert_eq!(control[0].location.page, Some(1));
                assert!(
                    control[0]
                        .message
                        .starts_with(&format!("{pages} occurrences")),
                    "{}",
                    control[0].message
                );
            } else {
                assert_eq!(control.len(), pages, "{construct} {pages}");
            }
        }
    }
}

#[test]
fn two_page_warning_constructs_share_the_ceiling_with_a_document_level_diagnostic() {
    let diagnostics = ceiling_diagnostics(
        1_024,
        &["A\\001B note", "co\\255operate"],
        DocumentLevel::InlineImage,
    );
    assert_eq!(diagnostics.len(), 3, "{diagnostics:?}");
    let counts: Vec<_> = diagnostics
        .iter()
        .map(|diagnostic| (diagnostic.construct.as_str(), diagnostic.location.page))
        .collect();
    assert!(counts.contains(&("control character U+0001", Some(1))));
    assert!(counts.contains(&("annotation text", Some(2))));
    assert!(counts.contains(&("inline image", Some(1))));
}

#[test]
fn annotation_warnings_below_the_ceiling_stay_one_per_page() {
    for pages in [3, 1_000] {
        let warnings = many_page_warnings(pages, "A\\001B note", "control character U+0001");
        assert_eq!(warnings.len(), pages);
        assert_eq!(warnings[pages - 1].location.page, Some(pages as u32));
        assert!(warnings[0].message.contains("from the text of this page"));
    }
}

#[derive(Clone, Copy, PartialEq)]
enum ImagePage {
    Scan,
    Flate(usize),
    Form,
    ControlNote,
    RepairedNote,
}

fn image_pdf(pages: usize, inline_first: bool, kind: impl Fn(usize) -> ImagePage) -> Vec<u8> {
    let jpeg = tiny_jpeg();
    let mut objects: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        Vec::new(),
        b"<< /Type /XObject /Subtype /Image /Width 16 /Height 16 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /Length 0 >>\nstream\n\nendstream".to_vec(),
    ];
    let mut jpeg_object = format!(
        "<< /Type /XObject /Subtype /Image /Width 16 /Height 16 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
        jpeg.len()
    )
    .into_bytes();
    jpeg_object.extend_from_slice(&jpeg);
    jpeg_object.extend_from_slice(b"\nendstream");
    objects.push(jpeg_object);
    objects.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec());
    let form_body = "q 40 0 0 40 20 400 cm /Im0 Do Q q 40 0 0 40 70 400 cm /Im0 Do Q";
    objects.push(
        format!(
            "<< /Type /XObject /Subtype /Form /BBox [0 0 612 792] /Resources << /XObject << /Im0 3 0 R >> >> /Length {} >>\nstream\n{form_body}\nendstream",
            form_body.len()
        )
        .into_bytes(),
    );
    let mut kids = Vec::new();
    for index in 0..pages {
        let mut body = String::new();
        if inline_first && index == 0 {
            body.push_str("BI /W 1 /H 1 /CS /G /BPC 8 ID x EI ");
        }
        let mut annots = String::new();
        match kind(index) {
            ImagePage::Scan => body.push_str("q 612 0 0 792 0 0 cm /Im1 Do Q"),
            ImagePage::Flate(images) => {
                body.push_str("BT /F1 12 Tf 72 700 Td (Page) Tj ET ");
                for image in 0..images {
                    body.push_str(&format!(
                        "q 40 0 0 40 {} 400 cm /Im0 Do Q ",
                        20 + 27 * image
                    ));
                }
            }
            ImagePage::Form => body.push_str("BT /F1 12 Tf 72 700 Td (Page) Tj ET /Fm0 Do"),
            note => {
                let contents = if note == ImagePage::ControlNote {
                    "A\\001B note"
                } else {
                    "co\\255operate"
                };
                objects.push(
                    format!(
                        "<< /Type /Annot /Subtype /FreeText /Rect [10 10 200 40] /Contents ({contents}) >>"
                    )
                    .into_bytes(),
                );
                annots = format!(" /Annots [{} 0 R]", objects.len());
            }
        }
        objects.push(stream_object(&body).into_bytes());
        objects.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents {} 0 R /Resources << /Font << /F1 5 0 R >> /XObject << /Im0 3 0 R /Im1 4 0 R /Fm0 6 0 R >> >>{annots} >>",
                objects.len()
            )
            .into_bytes(),
        );
        kids.push(format!("{} 0 R", objects.len()));
    }
    objects[1] = format!(
        "<< /Type /Pages /Count {pages} /Kids [{}] >>",
        kids.join(" ")
    )
    .into_bytes();
    numbered_pdf(&objects)
}

fn image_diagnostics(
    pages: usize,
    inline_first: bool,
    kind: impl Fn(usize) -> ImagePage,
) -> Vec<Diagnostic> {
    parse_pdf(
        &image_pdf(pages, inline_first, kind),
        &ProcessingLimits::default(),
        &WorkControl::without_deadline(crate::document_security::CancellationToken::new()),
    )
    .unwrap_or_else(|error| panic!("{pages} pages: {error}"))
    .document
    .diagnostics
}

fn of_construct<'a>(diagnostics: &'a [Diagnostic], construct: &str) -> Vec<&'a Diagnostic> {
    diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.construct == construct)
        .collect()
}

#[test]
fn image_only_pages_past_the_ceiling_are_summarised() {
    for pages in [1_025, 3_000] {
        let diagnostics = image_diagnostics(pages, false, |_| ImagePage::Scan);
        let warnings = of_construct(&diagnostics, "image-only page");
        assert_eq!(warnings.len(), 1, "{pages}");
        assert_eq!(warnings[0].location.page, None);
        assert_eq!(
            warnings[0].message,
            format!("{pages} image-only PDF pages, the first page 1, were preserved as non-editable image fallbacks.")
        );
    }
}

#[test]
fn omitted_images_past_the_ceiling_are_summarised() {
    for (pages, images) in [(100, 11), (1_100, 1), (50, 21)] {
        let diagnostics = image_diagnostics(pages, false, |_| ImagePage::Flate(images));
        let warnings = of_construct(&diagnostics, "painted XObject");
        assert_eq!(warnings.len(), 1, "{pages}x{images}");
        assert_eq!(warnings[0].location.page, Some(1));
        assert_eq!(
            warnings[0].message,
            format!("{} PDF XObjects on {pages} pages, the first on page 1, are not JPEG images in the bounded PDF-1 subset and were omitted.", pages * images)
        );
    }
}

#[test]
fn omitted_form_images_past_the_ceiling_are_summarised_with_the_first_form() {
    let diagnostics = image_diagnostics(600, false, |_| ImagePage::Form);
    let warnings = of_construct(&diagnostics, "Form XObject image");
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].location.page, Some(1));
    assert_eq!(
        warnings[0].message,
        "1200 PDF images inside Form XObjects on 600 pages, the first on page 1 inside Form XObject Fm0, are not JPEG images in the bounded PDF-1 subset and were omitted."
    );
    let few = image_diagnostics(3, false, |_| ImagePage::Form);
    assert_eq!(of_construct(&few, "Form XObject image").len(), 6);
}

#[test]
fn image_warnings_below_the_ceiling_stay_individual() {
    let diagnostics = image_diagnostics(100, false, |_| ImagePage::Flate(10));
    assert_eq!(of_construct(&diagnostics, "painted XObject").len(), 1_000);
    let diagnostics = image_diagnostics(1_024, false, |_| ImagePage::Scan);
    assert_eq!(of_construct(&diagnostics, "image-only page").len(), 1_024);
}

#[test]
fn mixed_page_warnings_never_exceed_the_ceiling() {
    for pages in [1_023, 1_024, 1_025, 1_100] {
        let diagnostics = image_diagnostics(pages, true, |index| match index % 4 {
            0 => ImagePage::Scan,
            1 => ImagePage::Flate(3),
            2 => ImagePage::ControlNote,
            _ => ImagePage::RepairedNote,
        });
        assert!(diagnostics.len() <= MAX_DIAGNOSTICS, "{pages}");
        for construct in [
            "image-only page",
            "painted XObject",
            "control character U+0001",
            "annotation text",
        ] {
            assert!(
                !of_construct(&diagnostics, construct).is_empty(),
                "{pages} {construct}"
            );
        }
        assert_eq!(of_construct(&diagnostics, "inline image").len(), 1);
    }
}

#[test]
fn a_document_level_diagnostic_never_refuses_a_scan_at_the_ceiling() {
    for pages in [1_022, 1_023, 1_024, 1_025, 1_026] {
        let diagnostics = image_diagnostics(pages, true, |_| ImagePage::Scan);
        assert!(diagnostics.len() <= MAX_DIAGNOSTICS, "{pages}");
        assert_eq!(
            of_construct(&diagnostics, "inline image").len(),
            1,
            "{pages}"
        );
    }
}

#[test]
fn a_ten_thousand_page_scan_converts_with_one_summary() {
    let diagnostics = image_diagnostics(10_000, false, |_| ImagePage::Scan);
    let warnings = of_construct(&diagnostics, "image-only page");
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0]
        .message
        .starts_with("10000 image-only PDF pages"));
}
