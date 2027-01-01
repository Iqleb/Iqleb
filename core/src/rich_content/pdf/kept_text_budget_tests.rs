use super::parse_pdf;
use super::test_support::HELVETICA;
use crate::document_security::{ProcessingLimits, SafetyCode, WorkControl};
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use std::io::Cursor;

const PAGES: usize = 3;
const RUNS_PER_PAGE: usize = 10;
const RUN_BYTES: u64 = 100;
const PASS_BYTES: u64 = PAGES as u64 * RUNS_PER_PAGE as u64 * RUN_BYTES;

fn jpeg_image() -> Vec<u8> {
    let image = DynamicImage::ImageRgb8(RgbImage::from_pixel(1, 1, Rgb([0xD2, 0x28, 0x28])));
    let mut output = Cursor::new(Vec::new());
    image.write_to(&mut output, ImageFormat::Jpeg).unwrap();
    let bytes = output.into_inner();
    [
        format!("<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n", bytes.len()).as_bytes(),
        &bytes,
        b"\nendstream",
    ]
    .concat()
}

fn unreadable_image() -> Vec<u8> {
    [
        b"<< /Type /XObject /Subtype /Image /Width 60 /Height 20 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /Length 4 >>\nstream\n".as_slice(),
        b"abcd",
        b"\nendstream",
    ]
    .concat()
}

fn scan(image: &[u8]) -> Vec<u8> {
    let line = format!("({}) Tj T*\n", "x".repeat(RUN_BYTES as usize));
    let content = format!(
        "q 400 0 0 100 50 600 cm /Im0 Do Q BT /F1 12 Tf 3 Tr 14 TL 60 700 Td\n{}ET",
        line.repeat(RUNS_PER_PAGE)
    );
    let mut objects: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        format!(
            "<< /Type /Pages /Kids [{}] /Count {PAGES} >>",
            (0..PAGES)
                .map(|index| format!("{} 0 R", 3 + index))
                .collect::<Vec<_>>()
                .join(" ")
        )
        .into_bytes(),
    ];
    for index in 0..PAGES {
        objects.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents {} 0 R /Resources << /Font << /F1 {} 0 R >> /XObject << /Im0 {} 0 R >> >> >>",
                3 + PAGES + index,
                3 + 3 * PAGES,
                3 + 2 * PAGES + index
            )
            .into_bytes(),
        );
    }
    for _ in 0..PAGES {
        objects.push(
            [
                format!("<< /Length {} >>\nstream\n", content.len()).as_bytes(),
                content.as_bytes(),
                b"\nendstream",
            ]
            .concat(),
        );
    }
    for _ in 0..PAGES {
        objects.push(image.to_vec());
    }
    objects.push(HELVETICA.as_bytes().to_vec());
    let mut data = b"%PDF-1.4\n".to_vec();
    for (index, object) in objects.iter().enumerate() {
        data.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
        data.extend_from_slice(object);
        data.extend_from_slice(b"\nendobj\n");
    }
    data.extend_from_slice(b"trailer << /Root 1 0 R >>\n%%EOF\n");
    data
}

fn limits(max_text_bytes: u64) -> ProcessingLimits {
    let mut limits = ProcessingLimits::default();
    limits.pdf.max_text_bytes = max_text_bytes;
    limits
}

fn parse(
    image: &[u8],
    max_text_bytes: u64,
) -> Result<super::PdfImportReport, crate::document_security::SafetyError> {
    parse_pdf(
        &scan(image),
        &limits(max_text_bytes),
        &WorkControl::default(),
    )
}

fn text_of(report: &super::PdfImportReport) -> String {
    format!("{:?}", report.document)
}

#[test]
fn the_kept_pass_does_not_spend_the_text_budget_twice() {
    let budget = PASS_BYTES + PASS_BYTES / 2;
    let omitted = parse(&jpeg_image(), budget).expect("the omitted pass fits one budget");
    assert!(!text_of(&omitted).contains("xxxx"));
    let kept = parse(&unreadable_image(), budget).expect("the kept pass fits one budget");
    assert!(text_of(&kept).contains("xxxx"));
    let warnings: Vec<_> = kept
        .document
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.message.contains("kept because"))
        .collect();
    assert_eq!(warnings.len(), 1, "{:?}", kept.document.diagnostics);
    assert!(
        warnings[0]
            .message
            .starts_with("30 PDF text runs on 3 pages"),
        "{}",
        warnings[0].message
    );
}

#[test]
fn one_pass_of_the_scan_text_does_not_fit_half_the_budget() {
    let error = parse(&unreadable_image(), PASS_BYTES / 2).expect_err("half a pass");
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
}
