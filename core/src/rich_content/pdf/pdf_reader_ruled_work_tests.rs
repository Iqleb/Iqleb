use super::ruled_tables::RULED_STEPS;
use super::test_support::*;

const FEW: usize = 8;

fn lattice(rows: usize, underlines: usize) -> Vec<u8> {
    let mut content = String::new();
    let bottom = 780 - 9 * rows as i32;
    for row in 0..=rows {
        let y = 780 - 9 * row as i32;
        content.push_str(&format!("0.5 w 30 {y} m 330 {y} l S "));
    }
    for x in [30, 130, 230, 330] {
        content.push_str(&format!("0.5 w {x} 780 m {x} {bottom} l S "));
    }
    for line in 0..underlines {
        let y = 20 + line % 400;
        content.push_str(&format!("0.5 w 400 {y} m 500 {y} l S "));
    }
    content.push_str("BT /F1 5 Tf ");
    for row in 0..rows {
        for (column, x) in [36, 136, 236].into_iter().enumerate() {
            content.push_str(&format!(
                "1 0 0 1 {x} {} Tm (c{row}{column}) Tj ",
                773 - 9 * row as i32
            ));
        }
    }
    content.push_str("ET");
    font_pdf(&content, &[HELVETICA_WIN_ANSI])
}

fn steps(data: &[u8]) -> usize {
    RULED_STEPS.set(0);
    converts(data);
    RULED_STEPS.get()
}

#[test]
fn ruled_grid_work_is_linear_in_the_rows_of_a_grid() {
    assert_linear(FEW, 16, |count| steps(&lattice(count, 0)));
}

#[test]
fn ruled_grid_work_is_linear_in_the_loose_rules_of_a_page() {
    assert_linear(FEW, 16, |count| steps(&lattice(FEW, 4 * count)));
}
