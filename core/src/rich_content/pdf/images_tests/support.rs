use super::super::test_support::*;
use super::super::*;

pub(super) fn inline_page(image: &[u8]) -> Vec<u8> {
    let mut content = b"q 100 0 0 100 72 500 cm\n".to_vec();
    content.extend_from_slice(image);
    content.extend_from_slice(b"\nQ\nBT /F1 12 Tf 72 400 Td (Text after the image) Tj ET\n");
    content_pdf(&content)
}

pub(super) fn inline_report(data: &[u8]) -> PdfImportReport {
    parse_pdf(data, &ProcessingLimits::default(), &WorkControl::default())
        .expect("inline image converts")
}

pub(super) fn inline_messages(report: &PdfImportReport) -> Vec<String> {
    report
        .document
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.construct == "inline image")
        .map(|diagnostic| diagnostic.message.clone())
        .collect()
}

pub(super) fn decode_image_pdf(colour_space: &str, entries: &str, content: &str) -> Vec<u8> {
    let jpeg = tiny_jpeg();
    let mut pdf = format!("%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /XObject << /Im1 5 0 R >> /Font << /F1 6 0 R >> >> /Contents 4 0 R >>\nendobj\n4 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n6 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n7 0 obj\n[1 0]\nendobj\n8 0 obj\n[0 1]\nendobj\n9 0 obj\n<< /N 3 /Length 1 >>\nstream\nx\nendstream\nendobj\n", content.len()).into_bytes();
    pdf.extend_from_slice(
        format!("5 0 obj\n<< /Type /XObject /Subtype /Image /Width 16 /Height 16 /ColorSpace {colour_space} /BitsPerComponent 8 /Filter /DCTDecode {entries} /Length {} >>\nstream\n", jpeg.len()).as_bytes(),
    );
    pdf.extend_from_slice(&jpeg);
    pdf.extend_from_slice(b"\nendstream\nendobj\ntrailer << /Root 1 0 R >>\n%%EOF\n");
    pdf
}

pub(super) fn decode_warnings(report: &PdfImportReport) -> Vec<String> {
    report
        .document
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.construct == "painted XObject")
        .map(|diagnostic| diagnostic.message.clone())
        .collect()
}
