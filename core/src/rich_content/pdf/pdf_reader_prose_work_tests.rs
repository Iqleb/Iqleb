use super::prose_columns::PROSE_COLUMN_STEPS;
use super::test_support::*;
use super::*;
use crate::test_support::Lcg;

const FEW: usize = 6;

fn sentence(rng: &mut Lcg, words: usize) -> String {
    (0..words)
        .map(|_| format!("w{:03x}", rng.next() % 4096))
        .collect::<Vec<_>>()
        .join(" ")
}

fn line_at(x: i32, y: i32, text: &str) -> String {
    format!("BT /F1 8 Tf {x} {y} Td ({text}) Tj ET ")
}

fn two_columns(lines: usize) -> Vec<u8> {
    let mut rng = Lcg(21);
    let mut content = String::new();
    for row in 0..lines {
        let y = 780 - 10 * row as i32;
        content.push_str(&line_at(36, y, &sentence(&mut rng, 6)));
        content.push_str(&line_at(330, y - 5, &sentence(&mut rng, 6)));
    }
    font_pdf(&content, &[HELVETICA_WIN_ANSI])
}

fn columns_above_full_width_lines(lines: usize) -> Vec<u8> {
    let mut rng = Lcg(23);
    let mut content = String::new();
    for row in 0..4 {
        let y = 780 - 10 * row;
        content.push_str(&line_at(36, y, &sentence(&mut rng, 6)));
        content.push_str(&line_at(330, y - 5, &sentence(&mut rng, 6)));
    }
    for row in 0..lines {
        content.push_str(&line_at(36, 700 - 10 * row as i32, &sentence(&mut rng, 16)));
    }
    font_pdf(&content, &[HELVETICA_WIN_ANSI])
}

fn prose_steps(data: &[u8]) -> usize {
    PROSE_COLUMN_STEPS.set(0);
    let _ = document_text(data, &ProcessingLimits::default());
    PROSE_COLUMN_STEPS.get()
}

#[test]
fn prose_column_reading_work_is_linear_in_the_lines_of_a_page() {
    assert_linear(FEW, 16, |count| prose_steps(&two_columns(count)));
}

#[test]
fn prose_band_splitting_work_is_linear_in_the_lines_of_a_page() {
    assert_linear(FEW, 16, |count| {
        prose_steps(&columns_above_full_width_lines(count))
    });
}
