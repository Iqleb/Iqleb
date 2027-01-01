use super::super::*;

fn ascii_dct_image_pdf(filter: &str, data: &[u8], content: &str) -> Vec<u8> {
    let mut pdf = format!("%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /XObject << /Im1 5 0 R >> /Font << /F1 6 0 R >> >> /Contents 4 0 R >>\nendobj\n4 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n6 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n", content.len()).into_bytes();
    pdf.extend_from_slice(
        format!("5 0 obj\n<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter {filter} /Length {} >>\nstream\n", data.len()).as_bytes(),
    );
    pdf.extend_from_slice(data);
    pdf.extend_from_slice(b"\nendstream\nendobj\ntrailer << /Root 1 0 R >>\n%%EOF\n");
    pdf
}

#[test]
fn ascii_stages_before_dct_count_toward_the_stream_budget() {
    let mut zeros = vec![b'z'; 1 << 20];
    zeros.extend_from_slice(b"~>");
    let data = ascii_dct_image_pdf(
        "[/ASCII85Decode /DCTDecode]",
        &zeros,
        "BT /F1 12 Tf 72 700 Td (t) Tj ET q 100 0 0 100 0 0 cm /Im1 Do Q",
    );
    let control = WorkControl::default();
    let mut limits = ProcessingLimits::default();
    limits.pdf.max_stream_bytes = 1 << 20;
    let error = parse_pdf(&data, &limits, &control).unwrap_err();
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
    assert_eq!(error.resource(), Some("decoded stream bytes"));
    limits.pdf.max_stream_bytes = 8 << 20;
    limits.pdf.max_all_stream_bytes = 1 << 20;
    let error = parse_pdf(&data, &limits, &control).unwrap_err();
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
    assert_eq!(error.resource(), Some("total decoded stream bytes"));
}

#[test]
fn an_image_with_an_invalid_ascii_stage_is_decoded_once_however_often_it_is_painted() {
    let mut data = b"ab".repeat(1 << 20);
    data.extend_from_slice(b"zz>");
    let mut content = String::from("BT /F1 12 Tf 72 700 Td (caption) Tj ET ");
    for index in 0..200 {
        content.push_str(&format!("q 120 0 0 80 72 {} cm /Im1 Do Q ", 100 + index));
    }
    let pdf = ascii_dct_image_pdf("[/ASCIIHexDecode /DCTDecode]", &data, &content);
    let mut limits = ProcessingLimits::default();
    limits.pdf.max_all_stream_bytes = 8 << 20;
    let report =
        parse_pdf(&pdf, &limits, &WorkControl::default()).expect("converts with the image omitted");
    assert!(report.document.media.is_empty());
    let omitted = report
        .document
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.construct == "painted XObject")
        .count();
    assert_eq!(omitted, 200);
}

#[test]
fn a_valid_ascii_encoded_image_is_decoded_once_however_often_it_is_painted() {
    let data = [b"ab".repeat(4096), b">".to_vec()].concat();
    let mut content = String::from("BT /F1 12 Tf 72 700 Td (caption) Tj ET ");
    for index in 0..200 {
        content.push_str(&format!("q 120 0 0 80 72 {} cm /Im1 Do Q ", 100 + index));
    }
    let pdf = ascii_dct_image_pdf("[/ASCIIHexDecode /DCTDecode]", &data, &content);
    let mut limits = ProcessingLimits::default();
    limits.pdf.max_all_stream_bytes = 64 << 10;
    let report = parse_pdf(&pdf, &limits, &WorkControl::default())
        .expect("one decode fits the total budget");
    assert_eq!(report.document.media.len(), 1);
}
