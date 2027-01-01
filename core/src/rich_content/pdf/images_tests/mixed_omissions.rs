use super::super::test_support::*;
use super::super::*;
use super::support::*;

fn two_image_pdf(first: &str, second: &str) -> Vec<u8> {
    let jpeg = tiny_jpeg();
    let mut pdf = String::from("%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /XObject << /Im1 5 0 R /Im2 6 0 R >> >> /Contents 4 0 R >>\nendobj\n");
    let content = "q 100 0 0 100 72 500 cm /Im1 Do Q q 100 0 0 100 72 300 cm /Im2 Do Q";
    pdf.push_str(&format!(
        "4 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n",
        content.len()
    ));
    let mut bytes = pdf.into_bytes();
    for (id, entries) in [(5, first), (6, second)] {
        let filter = if entries == "FLATE" {
            "/FlateDecode"
        } else {
            "/DCTDecode"
        };
        let entries = entries.replace("FLATE", "");
        bytes.extend_from_slice(
            format!("{id} 0 obj\n<< /Type /XObject /Subtype /Image /Width 16 /Height 16 /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter {filter} {entries} /Length {} >>\nstream\n", jpeg.len()).as_bytes(),
        );
        bytes.extend_from_slice(&jpeg);
        bytes.extend_from_slice(b"\nendstream\nendobj\n");
    }
    bytes.extend_from_slice(b"trailer << /Root 1 0 R >>\n%%EOF\n");
    bytes
}

#[test]
fn a_page_of_images_omitted_for_different_reasons_names_the_first_one_painted() {
    let soft = "has a /SMask soft mask that makes parts of it transparent";
    let decode = "has the non-default /Decode array [1 0] that remaps its colours";
    let flate = "is stored with FlateDecode, not as a JPEG image in the bounded PDF-1 subset";
    let cases = [
        ("/SMask 7 0 R", "/Decode [1 0]", soft),
        ("/Decode [1 0]", "/SMask 7 0 R", decode),
        ("FLATE", "/SMask 7 0 R", flate),
        ("/SMask 7 0 R", "FLATE", soft),
    ];
    for (first, second, reason) in cases {
        let pdf = two_image_pdf(first, second);
        let error = parse_pdf(&pdf, &ProcessingLimits::default(), &WorkControl::default())
            .expect_err("nothing on the page can be kept");
        assert_eq!(error.code(), SafetyCode::UnsupportedContent);
        assert_eq!(
            error.detail(),
            format!("page 1 has no text and only images that were omitted (the first: {reason}), so nothing on it could be kept"),
            "{first} then {second}"
        );
    }
}

#[test]
fn a_page_whose_first_omitted_image_is_inline_names_it() {
    let cases = [
        (
            "BI /W 1 /H 1 /CS /G /BPC 8 /F /Fl ID x\nEI ",
            "is not a JPEG image in the bounded PDF-1 subset",
        ),
        ("BI /W 1 /H 1 /BPC 8 ID ", "could not be read"),
    ];
    for (inline, reason) in cases {
        let content = format!("{inline}q 100 0 0 100 72 300 cm /Im1 Do Q");
        let pdf = decode_image_pdf("/DeviceRGB", "/SMask 7 0 R", &content);
        let error = parse_pdf(&pdf, &ProcessingLimits::default(), &WorkControl::default())
            .expect_err("nothing on the page can be kept");
        assert_eq!(
            error.detail(),
            format!("page 1 has no text and only images that were omitted (the first: {reason}), so nothing on it could be kept"),
            "{inline}"
        );
    }
}

#[test]
fn an_inline_decoded_jpeg_alone_on_a_page_refuses_naming_the_decode_array() {
    let mut image = b"BI /W 16 /H 16 /BPC 8 /F /DCT /CS /G /D [1 0] ID ".to_vec();
    image.extend_from_slice(&tiny_jpeg());
    image.extend_from_slice(b"\nEI");
    let pdf = decode_image_pdf("/DeviceGray", "", &String::from_utf8_lossy(&image));
    let error = parse_pdf(&pdf, &ProcessingLimits::default(), &WorkControl::default())
        .expect_err("nothing on the page can be kept");
    assert!(
        error
            .detail()
            .contains("that were omitted (the first: has a non-default /D or /Decode array"),
        "{}",
        error.detail()
    );
}

fn decoded_inline_report(entries: &str) -> PdfImportReport {
    let mut image = format!("BI /W 16 /H 16 /BPC 8 /F /DCT {entries} ID ").into_bytes();
    image.extend_from_slice(&tiny_jpeg());
    image.extend_from_slice(b"\nEI");
    inline_report(&inline_page(&image))
}

#[test]
fn an_inline_jpeg_with_a_non_default_decode_array_is_omitted_with_a_warning() {
    let omitted = [
        "/CS /G /D [1 0]",
        "/CS /G /Decode [1 0]",
        "/CS /RGB /D [1 0 1 0 1 0]",
        "/CS /RGB /D [0 1]",
        "/CS /CMYK /D [1 0 1 0 1 0 0 1]",
    ];
    for entries in omitted {
        let report = decoded_inline_report(entries);
        assert!(report.document.media.is_empty(), "{entries}");
        assert!(format!("{:?}", report.document).contains("Text after the image"));
        let messages = inline_messages(&report);
        assert_eq!(
            messages,
            ["This PDF inline image has a non-default /D or /Decode array that remaps its colours and was omitted."],
            "{entries}"
        );
    }
}

#[test]
fn an_inline_jpeg_with_an_identity_or_absent_decode_array_is_kept() {
    let kept = [
        "/CS /G",
        "/CS /G /D [0 1]",
        "/CS /G /Decode [0.0 1.0]",
        "/CS /RGB /D [0 1 0 1 0 1]",
        "/CS /CMYK",
        "/CS /CMYK /D [0 1 0 1 0 1 0 1]",
        "/CS /CMYK /D [1 0 1 0 1 0 1 0]",
    ];
    for entries in kept {
        let report = decoded_inline_report(entries);
        assert_eq!(report.document.media.len(), 1, "{entries}");
        assert!(inline_messages(&report).is_empty(), "{entries}");
    }
}
