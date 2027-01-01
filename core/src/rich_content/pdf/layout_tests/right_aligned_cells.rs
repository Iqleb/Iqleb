use super::super::test_support::*;
use super::super::*;
use super::header_over_joined_cells::tables;
use super::real_piece_positions::text_at;

const HEADER_X: [f64; 3] = [57.7, 82.6, 107.5];
const RIGHT_EDGE: [f64; 3] = [80.6, 105.5, 130.4];
const DIGIT_WIDTH: f64 = 5.56;

fn calc_rows(header: [&str; 3], rows: &[[&str; 3]]) -> String {
    let mut content = String::new();
    for (x, cell) in HEADER_X.iter().zip(header) {
        content += &text_at(*x, 700, cell);
    }
    for (index, row) in rows.iter().enumerate() {
        let y = 686 - 14 * index as i32;
        for (edge, cell) in RIGHT_EDGE.iter().zip(row) {
            content += &text_at(edge - DIGIT_WIDTH * cell.len() as f64, y, cell);
        }
    }
    content
}

#[test]
fn a_left_aligned_header_over_right_aligned_numbers_is_one_table() {
    let rows = [
        ["13", "977", "3"],
        ["26", "1954", "6"],
        ["39", "2931", "9"],
        ["52", "3908", "12"],
    ];
    let (order, grids) = tables(&calc_rows(["a", "b", "c"], &rows));
    assert_eq!(order, ["table"]);
    assert_eq!(grids[0].len(), 5);
    assert_eq!(grids[0][0], ["a", "b", "c"]);
    assert_eq!(grids[0][1..], rows);
}

#[test]
fn a_header_over_one_right_aligned_row_stays_refused() {
    let content = calc_rows(["a", "b", "c"], &[["13", "977", "3"]]);
    let pdf = font_pdf(&content, &[HELVETICA]);
    let result = parse_pdf(&pdf, &ProcessingLimits::default(), &WorkControl::default());
    assert!(result.is_err());
}
