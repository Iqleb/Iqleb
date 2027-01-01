use super::lexer::SCAN_STEPS;
use super::metadata::extract_metadata;
use super::test_support::assert_linear;
use super::*;
use crate::document_security::PdfLimits;
use crate::test_support::Lcg;

const FEW: usize = 64;

fn metadata_family(count: usize) -> Vec<u8> {
    let mut rng = Lcg(5);
    let mut data = b"%PDF-1.4\n".to_vec();
    for _ in 0..count {
        data.extend_from_slice(format!("trailer << /{} (", rng.name("K")).as_bytes());
    }
    data.extend_from_slice(") >> ".repeat(count).as_bytes());
    data.extend_from_slice(b"\n%%EOF\n");
    data
}

fn metadata_steps(data: &[u8]) -> usize {
    let control = WorkControl::default();
    let mut budget = PdfBudget::new(PdfLimits::default(), &control);
    let objects = BTreeMap::new();
    SCAN_STEPS.set(0);
    extract_metadata(data, &objects, b"<< >>", &mut budget, &control).expect("the family reads");
    SCAN_STEPS.get()
}

#[test]
fn the_info_dictionary_lookup_is_linear_in_its_input() {
    assert_linear(FEW, 64, |count| metadata_steps(&metadata_family(count)));
}
