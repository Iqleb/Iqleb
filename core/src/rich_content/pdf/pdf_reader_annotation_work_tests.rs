use super::lexer::SCAN_STEPS;
use super::test_support::{assert_linear, numbered_pdf};
use super::*;

const FEW: usize = 64;

fn shared_array_family(pages: usize) -> Vec<u8> {
    let mut objects = vec![String::new(), String::new()];
    let mut kids = Vec::new();
    objects.push(format!(
        "[{}]",
        (0..pages).map(|_| "9999 0 R").collect::<Vec<_>>().join(" ")
    ));
    for _ in 0..pages {
        objects.push(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Annots 3 0 R >>".to_owned(),
        );
        kids.push(format!("{} 0 R", objects.len()));
    }
    objects[0] = "<< /Type /Catalog /Pages 2 0 R >>".to_owned();
    objects[1] = format!(
        "<< /Type /Pages /Count {pages} /Kids [{}] >>",
        kids.join(" ")
    );
    numbered_pdf(&objects)
}

fn reader_steps(data: &[u8]) -> usize {
    SCAN_STEPS.set(0);
    let _ = parse_pdf(data, &ProcessingLimits::default(), &WorkControl::default());
    SCAN_STEPS.get()
}

#[test]
fn the_annotation_lookup_is_linear_in_its_input() {
    assert_linear(FEW, 64, |count| reader_steps(&shared_array_family(count)));
}
