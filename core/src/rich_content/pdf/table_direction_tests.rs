use super::visual_order_tests::pdf;
use super::*;

fn tables(data: &[u8]) -> Vec<SimpleTable> {
    let report = parse_pdf(data, &ProcessingLimits::default(), &WorkControl::default())
        .expect("the PDF converts");
    let mut found = Vec::new();
    for page in report.document.pages {
        let DocumentPageContent::Semantic(elements) = page.content else {
            continue;
        };
        for element in elements {
            if let PageElementContent::Table(table) = element.content {
                found.push(table);
            }
        }
    }
    found
}

fn rows(table: &SimpleTable) -> Vec<Vec<String>> {
    table
        .rows
        .iter()
        .map(|row| {
            row.cells
                .iter()
                .map(|cell| {
                    cell.paragraphs
                        .iter()
                        .flat_map(|paragraph| paragraph.runs.iter().map(|run| run.text.as_str()))
                        .collect()
                })
                .collect()
        })
        .collect()
}

fn grid(cells: &[[&str; 2]; 2]) -> Vec<u8> {
    pdf(&[
        (72.0, 700.0, cells[0][0]),
        (300.0, 700.0, cells[0][1]),
        (72.0, 680.0, cells[1][0]),
        (300.0, 680.0, cells[1][1]),
    ])
}

#[test]
fn a_right_to_left_table_keeps_its_first_column_at_the_right_edge() {
    let found = tables(&grid(&[["םלוע", "םולש"], ["םילקש", "ריחמ"]]));
    assert_eq!(found.len(), 1);
    assert_eq!(rows(&found[0]), [["שלום", "עולם"], ["מחיר", "שקלים"]]);
    assert_eq!(found[0].direction, TextDirection::RightToLeft);
}

#[test]
fn a_table_with_one_left_to_right_lettered_cell_keeps_page_order() {
    let found = tables(&grid(&[["םלוע", "hello"], ["םילקש", "ריחמ"]]));
    assert_eq!(rows(&found[0]), [["עולם", "hello"], ["שקלים", "מחיר"]]);
    assert_eq!(found[0].direction, TextDirection::LeftToRight);
}

#[test]
fn digit_cells_do_not_decide_the_table_direction() {
    let right_to_left = tables(&grid(&[["םלוע", "12"], ["םילקש", "34"]]));
    assert_eq!(rows(&right_to_left[0]), [["12", "עולם"], ["34", "שקלים"]]);
    assert_eq!(right_to_left[0].direction, TextDirection::RightToLeft);
    let digits = tables(&grid(&[["12", "56"], ["34", "78"]]));
    assert_eq!(rows(&digits[0]), [["12", "56"], ["34", "78"]]);
    assert_eq!(digits[0].direction, TextDirection::LeftToRight);
}

#[test]
fn a_latin_table_stays_left_to_right() {
    let found = tables(&grid(&[["a", "b"], ["c", "d"]]));
    assert_eq!(rows(&found[0]), [["a", "b"], ["c", "d"]]);
    assert_eq!(found[0].direction, TextDirection::LeftToRight);
}
