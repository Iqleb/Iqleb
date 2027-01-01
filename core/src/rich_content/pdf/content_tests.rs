use super::test_support::*;
use super::*;

mod forms;
mod graphics_state;
mod marked_content_depth;
mod page_streams;
mod paths;
mod text_matrix_shear;
mod text_state;

const SCALAR: &[u8] = include_bytes!("../../../tests/fixtures/pdf/contents-ordered-scalar.pdf");

const ARRAY: &[u8] = include_bytes!("../../../tests/fixtures/pdf/contents-ordered-array.pdf");

#[test]
fn content_stream_limits_are_per_member_and_aggregate() {
    let control = WorkControl::default();
    let mut limits = ProcessingLimits::default();
    limits.pdf.max_stream_bytes = 50;
    parse_pdf(ARRAY, &limits, &control).expect("each decoded stream is below 50 bytes");
    assert_eq!(
        parse_pdf(SCALAR, &limits, &control).unwrap_err().code(),
        SafetyCode::LimitExceeded
    );
    limits.pdf.max_all_stream_bytes = 50;
    let error = parse_pdf(ARRAY, &limits, &control).unwrap_err();
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
    assert_eq!(error.resource(), Some("total decoded stream bytes"));
}

#[test]
fn every_contents_reference_consumes_the_traversal_budget() {
    let control = WorkControl::default();
    let mut limits = ProcessingLimits::default();
    limits.pdf.max_reference_traversals = 5;
    parse_pdf(SCALAR, &limits, &control).expect("page tree and scalar reference fit");
    let error = parse_pdf(ARRAY, &limits, &control).unwrap_err();
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
    assert_eq!(error.resource(), Some("reference traversals"));
}

fn contents_pdf(array: &str, extra: &[(u32, &str)]) -> Vec<u8> {
    let first = stream_object("BT /F1 12 Tf 72 720 Td (Hello) Tj");
    let second = stream_object("( PDF) Tj ET");
    let mut objects = vec![(5, array), (6, first.as_str()), (7, second.as_str())];
    objects.extend_from_slice(extra);
    object_pdf("/Contents 5 0 R", &objects)
}

fn contents_refusal(array: &str, extra: &[(u32, &str)]) -> String {
    let error = parse_pdf(
        &contents_pdf(array, extra),
        &ProcessingLimits::default(),
        &WorkControl::default(),
    )
    .expect_err("an indirect Contents that is no stream or array of streams is refused");
    assert_eq!(error.code(), SafetyCode::UnsupportedContent, "{array}");
    error.detail().to_owned()
}

#[test]
fn an_indirect_contents_array_is_concatenated_like_the_inline_one() {
    assert_eq!(page_text(&contents_pdf("[6 0 R 7 0 R]", &[])), "Hello PDF");
}

#[test]
fn an_indirect_contents_array_spends_the_traversal_budget() {
    let data = contents_pdf("[6 0 R 7 0 R]", &[]);
    let mut limits = ProcessingLimits::default();
    limits.pdf.max_reference_traversals = 6;
    let error = parse_pdf(&data, &limits, &WorkControl::default()).unwrap_err();
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
    assert_eq!(error.resource(), Some("reference traversals"));
    limits.pdf.max_reference_traversals = 7;
    parse_pdf(&data, &limits, &WorkControl::default()).expect("the array and two streams fit");
}

#[test]
fn an_indirect_contents_that_is_no_stream_or_stream_array_is_refused() {
    let message = "Contents does not reference a stream";
    assert_eq!(contents_refusal("<< /Type /Foo >>", &[]), message);
    assert_eq!(contents_refusal("42", &[]), message);
    assert_eq!(
        contents_refusal("[6 0 R 8 0 R]", &[(8, "<< /A 1 >>")]),
        message
    );
    let looped = parse_pdf(
        &contents_pdf("[5 0 R]", &[]),
        &ProcessingLimits::default(),
        &WorkControl::default(),
    )
    .unwrap_err();
    assert_eq!(looped.code(), SafetyCode::Malformed);
    assert_eq!(
        contents_refusal("[8 0 R]", &[(8, "[6 0 R 7 0 R]")]),
        message
    );
}
