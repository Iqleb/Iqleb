use super::super::test_support::*;
use super::super::*;

pub(super) fn piece(x: f64, y: i32, text: &str) -> String {
    format!("BT /F1 14 Tf {x} {y} Td ({text}) Tj ET ")
}

fn weasyprint_rows(header: [&str; 2], rows: &[[&str; 2]]) -> String {
    let mut content = piece(64.5, 700, header[0]) + &piece(98.04, 700, header[1]);
    for (index, row) in rows.iter().enumerate() {
        let y = 683 - 17 * index as i32;
        content += &piece(64.5, y, row[0]);
        content += &piece(98.04, y, row[1]);
    }
    content
}

pub(super) fn tables(content: &str) -> (Vec<String>, Vec<Vec<Vec<String>>>) {
    let pdf = font_pdf(content, &[HELVETICA]);
    let report = parse_pdf(&pdf, &ProcessingLimits::default(), &WorkControl::default())
        .expect("page converts");
    let DocumentPageContent::Semantic(elements) = &report.document.pages[0].content else {
        panic!("page is not semantic");
    };
    let grids = elements
        .iter()
        .filter_map(|element| match &element.content {
            PageElementContent::Table(table) => Some(
                table
                    .rows
                    .iter()
                    .map(|row| {
                        row.cells
                            .iter()
                            .map(|cell| {
                                cell.paragraphs[0]
                                    .runs
                                    .iter()
                                    .map(|run| run.text.as_str())
                                    .collect()
                            })
                            .collect()
                    })
                    .collect(),
            ),
            _ => None,
        })
        .collect();
    (page_order(&report, 0), grids)
}

#[test]
fn a_one_letter_header_over_cells_three_points_apart_is_one_table() {
    let content = weasyprint_rows(
        ["a", "b"],
        &[["2414", "6993"], ["3802", "7579"], ["9614", "6423"]],
    );
    let (order, grids) = tables(&content);
    assert_eq!(order, ["table"]);
    assert_eq!(
        grids[0],
        [
            ["a", "b"],
            ["2414", "6993"],
            ["3802", "7579"],
            ["9614", "6423"]
        ]
    );
}

#[test]
fn a_header_whose_first_cells_are_joined_over_four_columns_is_one_table() {
    let xs = [64.5, 108.54, 142.08, 175.62];
    let rows = [
        ["name", "a", "b", "c"],
        ["hotel", "2414", "961", "1271"],
        ["foxtrot", "6993", "336", "2335"],
        ["golf", "4818", "1098", "4909"],
    ];
    let mut content = String::new();
    for (index, row) in rows.iter().enumerate() {
        for (x, cell) in xs.iter().zip(row) {
            content += &piece(*x, 700 - 17 * index as i32, cell);
        }
    }
    let (order, grids) = tables(&content);
    assert_eq!(order, ["table"]);
    assert_eq!(grids[0], rows);
}

#[test]
fn lines_of_the_same_word_count_without_a_spaced_header_stay_prose() {
    let content = piece(72.0, 700, "The quick brown fox")
        + &piece(72.0, 683, "Over the lazy dog")
        + &piece(72.0, 666, "And then some more");
    let (order, grids) = tables(&content);
    assert_eq!(order.len(), 3);
    assert!(grids.is_empty());
}
