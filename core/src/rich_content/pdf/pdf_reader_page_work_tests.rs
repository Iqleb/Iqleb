use super::layout::{BULLET_JOIN_STEPS, PAGE_WORK_STEPS};
use super::test_support::*;
use super::*;
use crate::test_support::Lcg;

const FEW: usize = 8;
const ROW_FEW: usize = 1024;

fn letter(rng: &mut Lcg) -> char {
    char::from(b'a' + (rng.next() % 26) as u8)
}

fn shared_row(markers: usize, words: usize) -> Vec<u8> {
    let mut rng = Lcg(11);
    let mut content = String::new();
    for index in 0..markers {
        content.push_str(&format!(
            "BT /F1 0.01 Tf {:.2} 700 Td (-) Tj ET ",
            0.03 * index as f64
        ));
    }
    for index in 0..words {
        content.push_str(&format!(
            "BT /F1 0.01 Tf {:.2} 700 Td ({}) Tj ET ",
            0.03 * (markers + index + 1) as f64,
            letter(&mut rng)
        ));
    }
    font_pdf(&content, &[HELVETICA_WIN_ANSI])
}

fn header_row(items: usize) -> Vec<u8> {
    let mut rng = Lcg(17);
    let mut content = String::new();
    for index in 0..items {
        content.push_str(&format!(
            "BT /F1 0.4 Tf {} 770 Td ({}) Tj ET ",
            36 + index,
            letter(&mut rng)
        ));
    }
    for row in 0..3 {
        for column in 0..3 {
            content.push_str(&format!(
                "BT /F1 6 Tf {} {} Td ({}) Tj ET ",
                36 + 22 * column,
                740 - 7 * row,
                rng.name("w")
            ));
        }
    }
    font_pdf(&content, &[HELVETICA_WIN_ANSI])
}

fn stacked_tables(tables: usize) -> Vec<u8> {
    let mut rng = Lcg(5);
    let mut y = 770;
    let mut content = String::new();
    for _ in 0..tables {
        for _ in 0..3 {
            for column in 0..3 {
                content.push_str(&format!(
                    "BT /F1 6 Tf {} {y} Td ({}) Tj ET ",
                    36 + 22 * column,
                    rng.name("w")
                ));
            }
            y -= 7;
        }
        content.push_str(&format!("BT /F1 6 Tf 36 {y} Td ({}) Tj ET ", rng.name("w")));
        y -= 7;
    }
    font_pdf(&content, &[HELVETICA_WIN_ANSI])
}

fn long_second_row(words: usize) -> Vec<u8> {
    let body = "a ".repeat(words);
    let content = format!(
        "BT /F1 6 Tf 36 700 Td (ab) Tj ET BT /F1 6 Tf 400 700 Td (cd) Tj ET BT /F1 6 Tf 36 686 Td ({body}\\001) Tj ET "
    );
    font_pdf(&content, &[HELVETICA_WIN_ANSI])
}

fn recoloured_overlap(pieces: usize) -> Vec<u8> {
    let mut content = String::from("BT /F1 6 Tf 36 700 Td ");
    for index in 0..pieces {
        let colour = if index % 2 == 0 {
            "1 0 0 rg"
        } else {
            "0 0 1 rg"
        };
        content.push_str(&format!("{colour} (a) Tj "));
    }
    content.push_str("ET BT /F1 6 Tf 37 700 Td (b) Tj ET ");
    font_pdf(&content, &[HELVETICA_WIN_ANSI])
}

fn marker_steps(data: &[u8]) -> usize {
    BULLET_JOIN_STEPS.set(0);
    let _ = document_text(data, &ProcessingLimits::default());
    BULLET_JOIN_STEPS.get()
}

fn page_steps(data: &[u8]) -> usize {
    PAGE_WORK_STEPS.set(0);
    let _ = document_text(data, &ProcessingLimits::default());
    PAGE_WORK_STEPS.get()
}

#[test]
fn marker_joining_work_is_linear_in_the_items_of_a_row() {
    assert_linear(ROW_FEW, 16, |count| marker_steps(&shared_row(count, count)));
}

#[test]
fn line_merging_work_is_linear_in_the_items_of_a_row() {
    assert_linear(FEW, 16, |count| page_steps(&shared_row(0, count)));
}

#[test]
fn header_filtering_work_is_linear_in_the_items_of_a_header() {
    assert_linear(FEW, 16, |count| page_steps(&header_row(count)));
}

#[test]
fn table_removal_work_is_linear_in_the_tables_of_a_page() {
    assert_linear(FEW, 16, |count| page_steps(&stacked_tables(count)));
}

#[test]
fn word_estimation_work_is_linear_in_the_length_of_an_item() {
    assert_linear(FEW, 16, |count| page_steps(&long_second_row(count)));
}

#[test]
fn piece_slicing_work_is_linear_in_the_pieces_of_an_item() {
    assert_linear(FEW, 16, |count| page_steps(&recoloured_overlap(count)));
}
