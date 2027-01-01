use super::tables::SPLIT_CELL_STEPS;
use super::test_support::*;
use super::*;
use crate::test_support::Lcg;

const FEW: usize = 6;

fn alternating_rows(rows: usize) -> Vec<u8> {
    let mut rng = Lcg(13);
    let mut content = String::new();
    for row in 0..rows {
        let y = 780 - 4 * row as i32;
        let (left, right) = if row % 2 == 0 { (36, 400) } else { (100, 300) };
        for x in [left, right] {
            content.push_str(&format!(
                "BT /F1 3 Tf {x} {y} Td ({:02x}) Tj ET ",
                rng.next() % 256
            ));
        }
    }
    font_pdf(&content, &[HELVETICA_WIN_ANSI])
}

fn cell_steps(rows: usize) -> usize {
    SPLIT_CELL_STEPS.set(0);
    let _ = document_text(&alternating_rows(rows), &ProcessingLimits::default());
    SPLIT_CELL_STEPS.get()
}

#[test]
fn joined_cell_splitting_work_is_linear_in_the_rows_of_a_page() {
    assert_linear(FEW, 16, cell_steps);
}
