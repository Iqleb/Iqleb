use super::lexer::SCAN_STEPS;
use super::test_support::assert_linear;
use super::*;
use crate::document_security::PdfLimits;
use crate::test_support::Lcg;

const FEW: usize = 64;

fn preflight_family(count: usize) -> Vec<u8> {
    let mut rng = Lcg(3);
    let mut data = b"%PDF-1.4\n".to_vec();
    for _ in 0..count {
        data.extend_from_slice(format!("trailer << /{} (", rng.name("K")).as_bytes());
    }
    data.extend_from_slice(") >> ".repeat(count).as_bytes());
    data.extend_from_slice(b"\n%%EOF\n");
    data
}

fn measured(run: impl FnOnce()) -> usize {
    SCAN_STEPS.set(0);
    run();
    SCAN_STEPS.get()
}

fn trailer_encryption_steps(data: &[u8]) -> usize {
    let control = WorkControl::default();
    let budget = PdfBudget::new(PdfLimits::default(), &control);
    measured(|| {
        reject_trailer_encryption(data, &budget, &control).expect("the family reads");
    })
}

#[test]
fn the_trailer_encryption_scan_is_linear_in_its_input() {
    assert_linear(FEW, 64, |count| {
        trailer_encryption_steps(&preflight_family(count))
    });
}
