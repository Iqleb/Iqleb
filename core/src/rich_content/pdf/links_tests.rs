use super::test_support::*;
use super::*;

const LINK: &str = "<< /Type /Annot /Subtype /Link /Rect [72 715 200 735] /A << /S /URI /URI (https://example.com/) >> >>";

fn limited(retained: u64) -> ProcessingLimits {
    let mut limits = ProcessingLimits::default();
    limits.pdf.max_retained_bytes = retained;
    limits
}

#[test]
fn a_page_with_a_link_reserves_the_link_work_from_the_retained_budget() {
    let linked = annotated_pdf("/Annots [6 0 R]", &[LINK]);
    let plain = annotated_pdf("", &[]);
    let limits = limited(2_000_000);

    parse_pdf(&plain, &limits, &WorkControl::default()).expect("a page without a link fits");
    let error = parse_pdf(&linked, &limits, &WorkControl::default()).unwrap_err();

    assert_eq!(error.code(), SafetyCode::LimitExceeded);
    parse_pdf(&linked, &limited(4_000_000), &WorkControl::default())
        .expect("the reservation fits a larger budget");
}

#[test]
fn a_page_without_a_link_reserves_the_extent_work_from_the_retained_budget() {
    let plain = annotated_pdf("", &[]);

    let error = parse_pdf(&plain, &limited(1_000_000), &WorkControl::default()).unwrap_err();

    assert_eq!(error.code(), SafetyCode::LimitExceeded);
    parse_pdf(&plain, &limited(2_000_000), &WorkControl::default())
        .expect("the extent reservation fits a larger budget");
}

fn linked_words(links: usize, target_bytes: usize) -> Vec<u8> {
    let words = vec!["a"; 60].join(" ");
    let content = format!("BT /F1 10 Tf 72 700 Td ({words}) Tj ET");
    let target = format!("https://example.com/{}", "a".repeat(target_bytes - 20));
    let refs: String = (0..links)
        .map(|index| format!("{} 0 R ", 6 + index))
        .collect();
    let mut data = format!(
        "%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R /Annots [{refs}] >>\nendobj\n4 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>\nendobj\n",
        content.len()
    );
    for index in 0..links {
        let left = 72 + 12 * index;
        data.push_str(&format!(
            "{} 0 obj\n<< /Type /Annot /Subtype /Link /Rect [{left} 698 {} 710] /A << /S /URI /URI ({target}) >> >>\nendobj\n",
            6 + index,
            left + 6
        ));
    }
    data.push_str("trailer\n<< /Size 99999 /Root 1 0 R >>\n%%EOF\n");
    data.into_bytes()
}

fn smallest_retained_limit(data: &[u8]) -> u64 {
    smallest_passing(|limit| parse_pdf(data, &limited(limit), &WorkControl::default()).is_ok())
}

#[test]
fn every_linked_span_is_charged_to_the_retained_budget() {
    let target_bytes = 1_000;
    let one = smallest_retained_limit(&linked_words(1, target_bytes));
    let sixty = smallest_retained_limit(&linked_words(60, target_bytes));

    assert!(
        sixty - one >= 59 * 2 * target_bytes as u64,
        "one link needs {one}, sixty need {sixty}"
    );
}
