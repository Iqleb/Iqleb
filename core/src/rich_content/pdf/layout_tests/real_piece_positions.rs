use super::super::tables::PLACED_WORDS;
use super::header_over_joined_cells::tables;

const COLUMNS: usize = 6;
const PITCH: f64 = 24.9;
const DIGIT_WIDTH: f64 = 5.56;

pub(super) fn text_at(x: f64, y: i32, text: &str) -> String {
    format!("BT /F1 10 Tf {x:.2} {y} Td ({text}) Tj ET ")
}

pub(super) fn sheet(rows: &[[&str; COLUMNS]]) -> String {
    let mut content = String::new();
    for (column, name) in ["a", "b", "c", "d", "e", "f"].iter().enumerate() {
        content += &text_at(57.7 + PITCH * column as f64, 700, name);
    }
    for (index, row) in rows.iter().enumerate() {
        let y = 686 - 14 * index as i32;
        for (column, cell) in row.iter().enumerate() {
            let edge = 80.5 + PITCH * column as f64;
            content += &text_at(edge - DIGIT_WIDTH * cell.len() as f64, y, cell);
        }
    }
    content
}

pub(super) fn numbers(count: usize) -> Vec<[&'static str; COLUMNS]> {
    let pattern = [
        ["13", "977", "3", "4210", "58", "6"],
        ["26", "1954", "6", "8", "116", "12"],
        ["391", "2931", "9", "12630", "174", "18"],
        ["52", "3908", "12", "16840", "2", "24"],
    ];
    (0..count).map(|index| pattern[index % 4]).collect()
}

#[test]
fn a_line_of_six_joined_right_aligned_cells_is_placed_by_its_real_pieces() {
    let rows = numbers(4);
    let (order, grids) = tables(&sheet(&rows));
    assert_eq!(order, ["table"]);
    assert_eq!(grids[0].len(), 5);
    assert_eq!(grids[0][0], ["a", "b", "c", "d", "e", "f"]);
    assert_eq!(grids[0][1..], rows);
}

fn placed_words(rows: usize) -> usize {
    PLACED_WORDS.set(0);
    tables(&sheet(&numbers(rows)));
    PLACED_WORDS.get()
}

#[test]
fn placing_words_costs_a_number_of_steps_linear_in_the_rows() {
    let few = placed_words(8);
    let many = placed_words(64);
    assert!(few > 0);
    assert!(many < 9 * few, "{few} {many}");
}
