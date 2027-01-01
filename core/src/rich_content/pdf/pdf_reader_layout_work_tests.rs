use super::layout::BULLET_JOIN_STEPS;
use super::test_support::*;
use crate::test_support::Lcg;

const FEW: usize = 4;

fn bulleted_page(rows: usize) -> Vec<u8> {
    let mut rng = Lcg(3);
    let content = (0..rows)
        .map(|row| {
            let y = 740 - 14 * row as i32;
            let x = 90 + (rng.next() % 4) as i32;
            format!("{}{}", line(72, y, "-"), line(x, y, &rng.name("w")))
        })
        .collect::<String>();
    font_pdf(&content, &[HELVETICA])
}

fn bullet_steps(rows: usize) -> usize {
    BULLET_JOIN_STEPS.set(0);
    converts(&bulleted_page(rows));
    BULLET_JOIN_STEPS.get()
}

#[test]
fn bullet_joining_work_is_linear_in_the_items_of_a_page() {
    assert_linear(FEW, 16, bullet_steps);
}
