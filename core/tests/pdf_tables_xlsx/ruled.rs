use std::fmt::Write;

use iqleb_core::OutputFormat;

use super::support::{expected, grid_of, pdf_bytes, read_sheets, to_format, to_xlsx, Sheet};

const COLUMNS: [i32; 4] = [72, 192, 312, 432];

fn lattice(top: i32, rows: usize, left: i32, right: i32, columns: &[i32]) -> String {
    let mut lines = String::new();
    for row in 0..=rows {
        let y = top - 18 * row as i32;
        write!(lines, "0.5 w {left} {y} m {right} {y} l S ").unwrap();
    }
    for x in columns.iter().copied().chain([right]) {
        write!(
            lines,
            "0.5 w {x} {top} m {x} {} l S ",
            top - 18 * rows as i32
        )
        .unwrap();
    }
    lines
}

fn grid_lines(top: i32, rows: usize) -> String {
    let columns: Vec<i32> = COLUMNS.iter().map(|x| x - 6).collect();
    lattice(top, rows, columns[0], 552, &columns)
}

fn text(items: &[(i32, i32, &str)]) -> String {
    let mut content = String::from("BT /F1 10 Tf ");
    for (x, y, text) in items {
        write!(content, "1 0 0 1 {x} {y} Tm ({text}) Tj ").unwrap();
    }
    content + "ET"
}

fn rows_at(
    top: i32,
    offsets: &[[i32; 4]],
    rows: &[&[&'static str]],
) -> Vec<(i32, i32, &'static str)> {
    let mut items = Vec::new();
    for (row, cells) in rows.iter().enumerate() {
        for (column, cell) in cells.iter().enumerate() {
            if !cell.is_empty() {
                items.push((
                    COLUMNS[column] + offsets[row % offsets.len()][column],
                    top - 12 - 18 * row as i32,
                    *cell,
                ));
            }
        }
    }
    items
}

fn sheets(content: String) -> Vec<Sheet> {
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("ruled.pdf");
    std::fs::write(&input, pdf_bytes("", &[content])).unwrap();
    let (result, output) = to_xlsx(&input);
    result.expect("ruled page converts");
    read_sheets(&output)
}

fn markdown(content: String) -> String {
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("page.pdf");
    std::fs::write(&input, pdf_bytes("", &[content])).unwrap();
    let (result, output) = to_format(&input, OutputFormat::Markdown, None);
    result.expect("page converts");
    std::fs::read_to_string(output).unwrap()
}

const RAGGED: [[i32; 4]; 3] = [[0, 0, 0, 0], [30, 41, 7, 52], [58, 12, 75, 3]];

#[test]
fn a_ruled_table_with_text_too_ragged_to_anchor_and_an_empty_cell_is_found() {
    let rows: &[&[&str]] = &[
        &["Item", "Qty", "Price", "Total"],
        &["Widget", "2", "5.00", "10.00"],
        &["Gadget", "", "7.50", "7.50"],
        &["Total", "3", "", "17.50"],
    ];
    let plain = rows_at(712, &RAGGED, rows);
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("unruled.pdf");
    std::fs::write(&input, pdf_bytes("", &[text(&plain)])).unwrap();
    assert!(to_xlsx(&input).0.is_err());
    let found = sheets(grid_lines(712, 4) + &text(&plain));
    assert_eq!(found.len(), 1);
    assert_eq!(grid_of(&found[0], 4, 4), expected(rows));
}

#[test]
fn a_ruled_table_with_a_ragged_row_keeps_its_shape() {
    let rows: &[&[&str]] = &[
        &["A", "B", "C", "D"],
        &["1", "2", "3", "4"],
        &["5", "", "", ""],
        &["7", "8", "9", "10"],
    ];
    let found = sheets(grid_lines(712, 4) + &text(&rows_at(712, &RAGGED, rows)));
    assert_eq!(found.len(), 1);
    assert_eq!(grid_of(&found[0], 4, 4), expected(rows));
}

#[test]
fn adjacent_ruled_tables_with_the_same_columns_are_two_sheets() {
    let upper: &[&[&str]] = &[
        &["A", "B", "C", "D"],
        &["1", "2", "3", "4"],
        &["5", "6", "7", "8"],
    ];
    let lower: &[&[&str]] = &[
        &["E", "F", "G", "H"],
        &["9", "0", "1", "2"],
        &["3", "4", "5", "6"],
    ];
    let zero = [[0; 4]];
    let mut items = rows_at(712, &zero, upper);
    items.extend(rows_at(712 - 54 - 14, &zero, lower));
    let content = grid_lines(712, 3) + &grid_lines(712 - 54 - 14, 3) + &text(&items);
    let found = sheets(content);
    assert_eq!(found.len(), 2);
    assert_eq!(grid_of(&found[0], 3, 4), expected(upper));
    assert_eq!(grid_of(&found[1], 3, 4), expected(lower));
}

const PROSE: [&str; 5] = [
    "The quarter closed with steady growth in every region",
    "and the board expects the same pace through the autumn",
    "while costs remain flat across all of the departments",
    "so the plan for next year keeps the present headcount",
    "and revisits the budget once the final audit is done",
];

fn prose(top: i32) -> Vec<(i32, i32, &'static str)> {
    PROSE
        .iter()
        .enumerate()
        .map(|(line, text)| (72, top - 16 * line as i32, *text))
        .collect()
}

fn same_as_without_rules(rules: &str, items: &[(i32, i32, &str)]) {
    assert_eq!(
        markdown(rules.to_owned() + &text(items)),
        markdown(text(items)),
        "{rules}"
    );
}

#[test]
fn underlines_leave_prose_as_prose() {
    let rules: String = (0..5)
        .map(|line| {
            let y = 698 - 16 * line;
            format!("0.5 w 72 {y} m 500 {y} l S ")
        })
        .collect();
    same_as_without_rules(&rules, &prose(700));
}

#[test]
fn a_box_around_a_paragraph_leaves_it_as_prose() {
    same_as_without_rules("0.5 w 66 600 480 120 re S ", &prose(700));
}

#[test]
fn a_page_border_leaves_prose_as_prose() {
    same_as_without_rules("1 w 20 20 572 752 re S ", &prose(700));
}

#[test]
fn a_single_rectangle_is_not_a_table() {
    same_as_without_rules("0.5 w 66 560 300 160 re S ", &prose(700));
}

#[test]
fn a_rule_under_a_title_leaves_the_page_as_prose() {
    let mut items = vec![(72, 740, "Quarterly review")];
    items.extend(prose(700));
    same_as_without_rules("1 w 72 732 m 540 732 l S ", &items);
}

#[test]
fn a_page_border_with_a_title_rule_leaves_prose_as_prose() {
    let mut items = vec![(72, 740, "Quarterly review")];
    items.extend(prose(700));
    same_as_without_rules("1 w 20 20 572 752 re S 1 w 20 732 m 592 732 l S ", &items);
}
