use super::tables::TABLE_RUN_STEPS;
use super::test_support::*;
use crate::test_support::Lcg;

const FEW: usize = 2;

fn word(rng: &mut Lcg) -> String {
    format!("w{:x}", rng.next() % 4096)
}

fn row(rng: &mut Lcg, y: i32, columns: usize) -> String {
    (0..columns)
        .map(|column| {
            let x = 36 + 22 * column as i32;
            format!("BT /F1 6 Tf {x} {y} Td ({}) Tj ET ", word(rng))
        })
        .collect()
}

fn stacked_tables(tables: usize) -> Vec<u8> {
    let mut rng = Lcg(5);
    let mut y = 770;
    let mut content = String::new();
    for _ in 0..tables {
        for _ in 0..3 {
            content.push_str(&row(&mut rng, y, 3));
            y -= 7;
        }
        content.push_str(&format!(
            "BT /F1 6 Tf 36 {y} Td ({}) Tj ET ",
            word(&mut rng)
        ));
        y -= 7;
    }
    font_pdf(&content, &[HELVETICA_WIN_ANSI])
}

fn wide_table(columns: usize, rows: usize) -> Vec<u8> {
    let mut rng = Lcg(9);
    let cell = |rng: &mut Lcg, y: i32, column: usize| {
        format!(
            "BT /F1 3 Tf {} {y} Td ({:02x}) Tj ET ",
            12 * column + 12,
            rng.next() % 256
        )
    };
    let mut content = String::new();
    let mut y = 780;
    for column in 0..columns {
        content.push_str(&cell(&mut rng, y, column));
    }
    for _ in 0..rows {
        y -= 4;
        for column in columns - 2..columns {
            content.push_str(&cell(&mut rng, y, column));
        }
    }
    font_pdf(&content, &[HELVETICA_WIN_ANSI])
}

fn table_steps(data: &[u8]) -> usize {
    TABLE_RUN_STEPS.set(0);
    converts(data);
    TABLE_RUN_STEPS.get()
}

#[test]
fn table_anchoring_work_is_linear_in_the_cells_of_a_page() {
    assert_linear(6, 16, |count| table_steps(&wide_table(count, count)));
}

#[test]
fn table_detection_work_is_linear_in_the_tables_of_a_page() {
    assert_linear(FEW, 16, |count| table_steps(&stacked_tables(count)));
}
