use super::super::*;
use super::support::*;

const DECODE_TEXT_PAGE: &str =
    "BT /F1 12 Tf 72 700 Td (caption) Tj ET q 100 0 0 100 72 500 cm /Im1 Do Q";

fn decode_image_report(colour_space: &str, entries: &str) -> PdfImportReport {
    let pdf = decode_image_pdf(colour_space, entries, DECODE_TEXT_PAGE);
    parse_pdf(&pdf, &ProcessingLimits::default(), &WorkControl::default())
        .expect("converts with or without the image")
}

#[test]
fn a_jpeg_with_an_identity_or_absent_decode_array_is_kept() {
    let kept = [
        ("/DeviceGray", ""),
        ("/DeviceGray", "/Decode [0 1]"),
        ("/DeviceGray", "/Decode [0.0 1.0]"),
        ("/DeviceGray", "/Decode [ 0 1 ]"),
        ("/DeviceGray", "/Decode []"),
        ("/DeviceGray", "/Decode [0 1 1 0]"),
        ("/DeviceRGB", ""),
        ("/DeviceRGB", "/Decode [0 1 0 1 0 1]"),
        ("/DeviceRGB", "/Decode [0 1 0 1 0 1 1 0]"),
        ("/DeviceCMYK", ""),
        ("/DeviceCMYK", "/Decode [0 1 0 1 0 1 0 1]"),
        ("/DeviceCMYK", "/Decode [ 1 0 1 0 1 0 1 0 ]"),
        ("/DeviceCMYK", "/Decode [1 0 1 0 1 0 1 0 0 1]"),
        ("[/ICCBased 9 0 R]", "/Decode [0 1 0 1 0 1]"),
    ];
    for (colour_space, entries) in kept {
        let report = decode_image_report(colour_space, entries);
        assert_eq!(report.document.media.len(), 1, "{colour_space} {entries}");
        assert!(
            decode_warnings(&report).is_empty(),
            "{colour_space} {entries}"
        );
    }
}

#[test]
fn a_jpeg_with_a_non_default_decode_array_is_omitted_naming_the_array() {
    let omitted = [
        ("/DeviceGray", "/Decode [1 0]"),
        ("/DeviceGray", "/Decode [0 0.5]"),
        ("/DeviceGray", "/Decode [1 0 1 0]"),
        ("/DeviceGray", "/Decode 7 0 R"),
        ("/DeviceGray", "/Decode 8 0 R"),
        ("/DeviceGray", "/Decode /Identity"),
        ("/DeviceGray", "/Decode [0 x]"),
        ("/DeviceRGB", "/Decode [1 0 1 0 1 0]"),
        ("/DeviceRGB", "/Decode [1 0 0 1 0 1]"),
        ("/DeviceRGB", "/Decode [0 1]"),
        ("/DeviceRGB", "/Decode [0 1 0 1 0]"),
        ("/DeviceCMYK", "/Decode [1 0 1 0 1 0 0 1]"),
        ("/DeviceCMYK", "/Decode [0 1 0 1 0 1 1 0]"),
        ("/DeviceCMYK", "/Decode [1 0 1 0 1 0]"),
        ("[/ICCBased 9 0 R]", "/Decode [1 0 1 0 1 0]"),
        ("[/ICCBased 9 0 R]", "/Decode [0 1 0]"),
    ];
    for (colour_space, entries) in omitted {
        let report = decode_image_report(colour_space, entries);
        assert!(report.document.media.is_empty(), "{colour_space} {entries}");
        let array = entries.strip_prefix("/Decode ").expect("decode entry");
        let warnings = decode_warnings(&report);
        assert_eq!(warnings.len(), 1, "{colour_space} {entries}");
        assert!(
            warnings[0].contains(&format!("non-default /Decode array {array} ")),
            "{}",
            warnings[0]
        );
        assert!(warnings[0].ends_with("and was omitted."), "{}", warnings[0]);
        assert!(format!("{:?}", report.document).contains("caption"));
    }
}

#[test]
fn a_decoded_or_masked_jpeg_painted_many_times_is_omitted_each_time() {
    let mut content = String::from("BT /F1 12 Tf 72 700 Td (caption) Tj ET ");
    for index in 0..200 {
        content.push_str(&format!("q 120 0 0 80 72 {} cm /Im1 Do Q ", 100 + index));
    }
    for (colour_space, entries) in [
        ("/DeviceGray", "/Decode [1 0]"),
        ("/DeviceRGB", "/SMask 7 0 R"),
    ] {
        let pdf = decode_image_pdf(colour_space, entries, &content);
        let report = parse_pdf(&pdf, &ProcessingLimits::default(), &WorkControl::default())
            .expect("converts with the image omitted");
        assert!(report.document.media.is_empty(), "{entries}");
        assert_eq!(decode_warnings(&report).len(), 200, "{entries}");
    }
}

#[test]
fn a_jpeg_with_a_mask_is_omitted_naming_the_mask() {
    let omitted = [
        ("/SMask 7 0 R", "/SMask soft mask"),
        ("/SMask 8 0 R", "/SMask soft mask"),
        ("/Mask 7 0 R", "/Mask stencil mask"),
        ("/Mask [0 40 0 40 0 40]", "/Mask colour-key array"),
        ("/Mask []", "/Mask colour-key array"),
        ("/SMaskInData 1", "non-zero /SMaskInData"),
        ("/SMaskInData 2", "non-zero /SMaskInData"),
    ];
    for (entries, label) in omitted {
        let report = decode_image_report("/DeviceRGB", entries);
        assert!(report.document.media.is_empty(), "{entries}");
        let warnings = decode_warnings(&report);
        assert_eq!(warnings.len(), 1, "{entries}");
        assert!(
            warnings[0].contains(&format!("has a {label} that makes")),
            "{}",
            warnings[0]
        );
        assert!(
            warnings[0].ends_with("transparent and was omitted."),
            "{}",
            warnings[0]
        );
        assert!(format!("{:?}", report.document).contains("caption"));
    }
}

#[test]
fn a_jpeg_without_an_effective_mask_is_kept() {
    let kept = ["", "/SMaskInData 0", "/Mask null", "/SMask null"];
    for entries in kept {
        let report = decode_image_report("/DeviceRGB", entries);
        assert_eq!(report.document.media.len(), 1, "{entries}");
        assert!(decode_warnings(&report).is_empty(), "{entries}");
    }
}

#[test]
fn a_page_with_only_a_non_jpeg_image_keeps_the_not_a_jpeg_refusal() {
    let pdf = String::from_utf8_lossy(&decode_image_pdf(
        "/DeviceRGB",
        "",
        "q 612 0 0 792 0 0 cm /Im1 Do Q",
    ))
    .replace("/DCTDecode", "/FlateDecode")
    .into_bytes();
    let error = parse_pdf(&pdf, &ProcessingLimits::default(), &WorkControl::default())
        .expect_err("nothing on the page can be kept");
    assert_eq!(
        error.detail(),
        "page 1 has no text and only images that are not a JPEG image in the bounded PDF-1 subset, so nothing on it could be kept"
    );
}
