use super::lexer::SCAN_STEPS;
use super::test_support::assert_linear;
use super::*;
use crate::document_security::PdfLimits;

const FEW: usize = 64;

fn measured_steps(dict: &[u8]) -> usize {
    let control = WorkControl::default();
    let budget = PdfBudget::new(PdfLimits::default(), &control);
    let mut objects = BTreeMap::new();
    objects.insert(
        ObjectId {
            number: 1,
            generation: 0,
        },
        RawObject {
            dict,
            kind: None,
            stream: None,
            position: 0,
        },
    );
    SCAN_STEPS.set(0);
    reject_encrypted_xref_streams_and_actions(&objects, &budget, &control)
        .expect("the family reads");
    SCAN_STEPS.get()
}

fn nested_frames(count: usize) -> Vec<u8> {
    let mut data = b"<< /".to_vec();
    data.extend_from_slice(&b"K".repeat(count));
    data.extend_from_slice(b" ");
    data.extend_from_slice(&b"<< ".repeat(count));
    data.extend_from_slice(&b">> ".repeat(count));
    data.extend_from_slice(b">>");
    data
}

#[test]
fn the_action_scan_is_linear_in_its_input() {
    assert_linear(FEW, 64, |count| measured_steps(&nested_frames(count)));
}
