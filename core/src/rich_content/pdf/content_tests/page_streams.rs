use super::*;

fn shared_stream_pdf(pages: usize, content: &[u8]) -> Vec<u8> {
    let kids = (0..pages)
        .map(|index| format!("{} 0 R", 5 + index))
        .collect::<Vec<_>>()
        .join(" ");
    let mut data = b"%PDF-1.4\n".to_vec();
    data.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
    data.extend_from_slice(
        format!("2 0 obj\n<< /Type /Pages /Kids [{kids}] /Count {pages} >>\nendobj\n").as_bytes(),
    );
    data.extend_from_slice(
        b"3 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n",
    );
    data.extend_from_slice(
        format!("4 0 obj\n<< /Length {} >>\nstream\n", content.len()).as_bytes(),
    );
    data.extend_from_slice(content);
    data.extend_from_slice(b"\nendstream\nendobj\n");
    for index in 0..pages {
        data.extend_from_slice(
            format!(
                "{} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents 4 0 R >>\nendobj\n",
                5 + index
            )
            .as_bytes(),
        );
    }
    data.extend_from_slice(b"xref\n0 1\n0000000000 65535 f \ntrailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n0\n%%EOF\n");
    data
}

#[test]
fn shared_content_stream_is_decoded_once_for_every_page_that_uses_it() {
    let data = shared_stream_pdf(10, &b"q Q ".repeat(250));
    let mut limits = ProcessingLimits::default();
    limits.pdf.max_all_stream_bytes = 2_500;
    let report = parse_pdf(&data, &limits, &WorkControl::default())
        .expect("ten pages share one 1000-byte stream");
    assert_eq!(report.pages, 10);
}

#[test]
fn interpreted_content_ceiling_counts_a_shared_stream_once_per_page() {
    let data = shared_stream_pdf(10, &b"q Q ".repeat(250));
    let control = WorkControl::default();
    let mut limits = ProcessingLimits::default();
    limits.pdf.max_interpreted_content_bytes = 3_500;
    let error = parse_pdf(&data, &limits, &control).unwrap_err();
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
    assert_eq!(error.resource(), Some("interpreted content stream bytes"));
    assert_eq!(error.observed(), Some(4_000));
    assert_eq!(error.limit_value(), Some(3_500));
    assert!(error.detail().contains("on page 4"), "{}", error.detail());
}

#[test]
fn vector_pages_past_the_old_aggregate_ceiling_are_read() {
    let mut page = b"0 0 m 1 1 l S".to_vec();
    page.resize(1 << 20, b' ');
    let data = per_page_pdf(&vec![page; 40]);
    let report = parse_pdf(&data, &ProcessingLimits::default(), &WorkControl::default())
        .expect("40 MiB of drawing operators over 40 pages fit");
    assert_eq!(report.pages, 40);
}

#[test]
fn the_aggregate_content_ceiling_is_exact_and_says_what_is_counted() {
    let data = shared_stream_pdf(10, &b"q Q ".repeat(250));
    let control = WorkControl::default();
    let mut limits = ProcessingLimits::default();
    limits.pdf.max_interpreted_content_bytes = 10_000;
    parse_pdf(&data, &limits, &control).expect("observed equal to the limit passes");
    limits.pdf.max_interpreted_content_bytes = 9_999;
    let error = parse_pdf(&data, &limits, &control).unwrap_err();
    assert_eq!(error.resource(), Some("interpreted content stream bytes"));
    assert_eq!(error.observed(), Some(10_000));
    assert_eq!(error.limit_value(), Some(9_999));
    assert_eq!(
        error.detail(),
        "interpreted content stream bytes across pages reached 10000 on page 10, above the 9999 limit; drawing operators count, and a smaller file or fewer pages converts"
    );
}

#[test]
fn a_flate_bomb_page_is_refused_by_its_own_stream_bound_before_the_aggregate() {
    let data = filtered_pdf("/FlateDecode", &flate(&vec![b' '; 4 << 20]));
    let mut limits = ProcessingLimits::default();
    limits.pdf.max_stream_bytes = 1 << 20;
    limits.pdf.max_interpreted_content_bytes = 2 << 20;
    let error = parse_pdf(&data, &limits, &WorkControl::default()).unwrap_err();
    assert_eq!(error.resource(), Some("decoded stream bytes"));
}

fn per_page_pdf(contents: &[Vec<u8>]) -> Vec<u8> {
    let count = contents.len();
    let kids = (0..count)
        .map(|index| format!("{} 0 R", 3 + 2 * index))
        .collect::<Vec<_>>()
        .join(" ");
    let mut data = b"%PDF-1.4\n".to_vec();
    data.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
    data.extend_from_slice(
        format!("2 0 obj\n<< /Type /Pages /Kids [{kids}] /Count {count} >>\nendobj\n").as_bytes(),
    );
    for (index, content) in contents.iter().enumerate() {
        data.extend_from_slice(
            format!(
                "{} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents {} 0 R >>\nendobj\n",
                3 + 2 * index,
                4 + 2 * index
            )
            .as_bytes(),
        );
        data.extend_from_slice(
            format!(
                "{} 0 obj\n<< /Length {} >>\nstream\n",
                4 + 2 * index,
                content.len()
            )
            .as_bytes(),
        );
        data.extend_from_slice(content);
        data.extend_from_slice(b"\nendstream\nendobj\n");
    }
    data.extend_from_slice(b"trailer\n<< /Size 99999 /Root 1 0 R >>\n%%EOF\n");
    data
}

fn string_page(length: usize) -> Vec<u8> {
    [b"BT (".as_slice(), &vec![b'x'; length], b") Tj ET"].concat()
}

fn three_pages_with_second(second: Vec<u8>) -> Vec<u8> {
    per_page_pdf(&[b"q Q".to_vec(), second, b"q Q".to_vec()])
}

#[test]
fn the_content_token_refusal_names_the_page_and_what_is_counted() {
    let limits = ProcessingLimits::default();
    let control = WorkControl::default();
    parse_pdf(
        &three_pages_with_second(b"BT ET ".repeat(100_000)),
        &limits,
        &control,
    )
    .expect("200000 tokens on a page fit");
    let error = parse_pdf(
        &three_pages_with_second([b"BT ET ".repeat(100_000), b"BT".to_vec()].concat()),
        &limits,
        &control,
    )
    .unwrap_err();
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
    assert_eq!(error.stage(), "pdf-content");
    assert_eq!(error.resource(), Some("content tokens"));
    assert_eq!(error.observed(), Some(200_001));
    assert_eq!(error.limit_value(), Some(200_000));
    assert_eq!(
        error.detail(),
        "page 2 has more than 200,000 content tokens (operands and operators)"
    );
}

#[test]
fn the_literal_string_refusal_names_the_page_and_the_limit() {
    let limits = ProcessingLimits::default();
    let control = WorkControl::default();
    parse_pdf(
        &three_pages_with_second(string_page(4_096)),
        &limits,
        &control,
    )
    .expect("a 4096-byte string fits");
    let error = parse_pdf(
        &three_pages_with_second(string_page(4_097)),
        &limits,
        &control,
    )
    .unwrap_err();
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
    assert_eq!(error.stage(), "pdf-content");
    assert_eq!(error.resource(), Some("literal string bytes"));
    assert_eq!(error.observed(), Some(4_097));
    assert_eq!(error.limit_value(), Some(4_096));
    assert_eq!(
        error.detail(),
        "a string on page 2 is longer than 4,096 bytes"
    );
}
