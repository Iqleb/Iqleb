use super::support::{expected, grid_of, pdf_bytes, read_sheets, to_xlsx, Sheet};

const COLUMNS: [i32; 4] = [72, 192, 312, 432];

fn rows_at(top: i32, rows: &[&[&str]]) -> Vec<(i32, i32, String)> {
    let mut items = Vec::new();
    for (row, cells) in rows.iter().enumerate() {
        for (column, cell) in cells.iter().enumerate() {
            if !cell.is_empty() {
                items.push((COLUMNS[column], top - 18 * row as i32, (*cell).to_owned()));
            }
        }
    }
    items
}

fn content(items: &[(i32, i32, String)], rules: bool) -> String {
    let mut content = String::new();
    if rules {
        for row in 0..=4 {
            let y = 712 - 18 * row;
            content += &format!("0.5 w 66 {y} m 592 {y} l S ");
        }
    }
    content += "BT /F1 10 Tf ";
    for (x, y, text) in items {
        content += &format!("1 0 0 1 {x} {y} Tm ({text}) Tj ");
    }
    content + "ET"
}

fn convert(items: &[(i32, i32, String)], rules: bool) -> Result<Vec<Sheet>, String> {
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("page.pdf");
    std::fs::write(&input, pdf_bytes("", &[content(items, rules)])).unwrap();
    let (result, output) = to_xlsx(&input);
    match result {
        Ok(_) => Ok(read_sheets(&output)),
        Err(error) => Err(format!("{error:?}")),
    }
}

const STATEMENT: [&[&str]; 4] = [
    &["Item", "2024", "2023", "Change"],
    &["Revenue", "1,204.50", "1,100.00", "9.5%"],
    &["Costs", "(80.25)", "(75.00)", "7.0%"],
    &["Profit", "1,124.25", "1,025.00", "9.7%"],
];

#[test]
fn a_title_above_a_grid_leaves_the_grid_as_the_only_sheet() {
    let items = [
        vec![(72, 740, "Income statement".to_owned())],
        rows_at(700, &STATEMENT),
    ]
    .concat();
    let sheets = convert(&items, false).expect("detected");
    assert_eq!(sheets.len(), 1);
    assert_eq!(sheets[0].name, "p1-t1");
    assert_eq!(grid_of(&sheets[0], 4, 4), expected(&STATEMENT));
}

#[test]
fn a_header_block_above_a_grid_leaves_the_grid_as_the_only_sheet() {
    let items = [
        vec![
            (72, 760, "Invoice 1042".to_owned()),
            (432, 760, "Date 2026-10-01".to_owned()),
        ],
        rows_at(700, &STATEMENT),
    ]
    .concat();
    let sheets = convert(&items, false).expect("detected");
    assert_eq!(sheets.len(), 1);
    assert_eq!(grid_of(&sheets[0], 4, 4), expected(&STATEMENT));
}

#[test]
fn two_grids_on_one_page_are_two_sheets() {
    let first: [&[&str]; 3] = [
        &["A", "B", "C", "D"],
        &["1", "2", "3", "4"],
        &["5", "6", "7", "8"],
    ];
    let second: [&[&str]; 3] = [
        &["E", "F", "G", "H"],
        &["9", "0", "1", "2"],
        &["3", "4", "5", "6"],
    ];
    let items = [rows_at(700, &first), rows_at(500, &second)].concat();
    let sheets = convert(&items, false).expect("detected");
    let names: Vec<&str> = sheets.iter().map(|sheet| sheet.name.as_str()).collect();
    assert_eq!(names, ["p1-t1", "p1-t2"]);
    assert_eq!(grid_of(&sheets[0], 3, 4), expected(&first));
    assert_eq!(grid_of(&sheets[1], 3, 4), expected(&second));
}

#[test]
fn a_row_with_an_empty_cell_keeps_every_column_anchor() {
    let rows: [&[&str]; 4] = [
        &["A", "B", "C", "D"],
        &["1", "2", "3", "4"],
        &["5", "", "7", "8"],
        &["Total", "", "", "17.50"],
    ];
    let sheets = convert(&rows_at(700, &rows), false).expect("detected");
    assert_eq!(sheets.len(), 1);
    assert_eq!(grid_of(&sheets[0], 4, 4), expected(&rows));
}

#[test]
fn a_ruled_grid_with_a_title_and_an_empty_cell_is_one_sheet() {
    let rows: [&[&str]; 4] = [
        &["Description", "Qty", "Price", "Total"],
        &["Widget", "2", "5.00", "10.00"],
        &["Gadget", "1", "7.50", "7.50"],
        &["Total", "", "", "17.50"],
    ];
    let items = [
        vec![(72, 740, "Invoice 1042".to_owned())],
        rows_at(700, &rows),
    ]
    .concat();
    let sheets = convert(&items, true).expect("detected");
    assert_eq!(sheets.len(), 1);
    assert_eq!(grid_of(&sheets[0], 4, 4)[3], ["Total", "", "", "17.50"]);
}

#[test]
fn a_prose_only_page_keeps_refusing_with_no_table_detected() {
    let items: Vec<(i32, i32, String)> = (0..4)
        .map(|line| {
            (
                72,
                700 - 18 * line,
                format!("A line of prose number {line}"),
            )
        })
        .collect();
    let error = convert(&items, false).err().expect("no table");
    assert!(error.contains("no-table-detected"), "{error}");
}

#[test]
fn two_prose_columns_row_for_row_keep_refusing() {
    let items: Vec<(i32, i32, String)> = (0..4)
        .flat_map(|line| {
            [
                (
                    72,
                    700 - 18 * line,
                    "Left column prose that runs long here".to_owned(),
                ),
                (
                    250,
                    700 - 18 * line,
                    "Right column prose that runs long here".to_owned(),
                ),
            ]
        })
        .collect();
    assert!(convert(&items, false).is_err());
}

#[test]
fn a_short_row_far_below_a_grid_keeps_refusing() {
    let items = [
        rows_at(700, &STATEMENT),
        vec![(72, 560, "Total".to_owned()), (192, 560, "9".to_owned())],
    ]
    .concat();
    assert!(convert(&items, false).is_err());
}
