use super::super::super::dimensions::MAX_EXCEL_COLUMNS;
use super::super::shared_strings::SharedStrings;
use super::super::styles::Classification;
use super::errors::parse_error;
use super::walk::{walk_sheet_bounded, MAX_CELL_XML_BYTES};
use super::{walk_sheet, FormulaCounts, RowBound, WalkSummary};
use crate::IqlebError;
use calamine::Data;
use support::*;
#[test]
fn shared_string_cells_resolve_through_the_table() {
    let mut temp = tempfile::tempfile().unwrap();
    use std::io::Write;
    temp.write_all(b"<sst><si><t>Amina</t></si><si><t>Omar</t></si></sst>")
        .unwrap();
    let shared = super::super::shared_strings::from_temp_file(temp).unwrap();

    let rows = walk(
        r#"<row r="1"><c r="A1" t="s"><v>1</v></c></row>"#,
        &no_styles(),
        &shared,
    );
    assert!(matches!(&rows[0][0], Data::String(s) if s == "Omar"));
}
#[test]
fn a_walk_abandoned_partway_leaves_the_next_walk_resolving_every_string() {
    use std::io::Write;
    let long = "x".repeat(10_000);
    let mut temp = tempfile::tempfile().unwrap();
    write!(
        temp,
        "<sst><si><t>Amina</t></si><si><t>{long}</t></si><si><t>Omar</t></si><si><t>Zara</t></si></sst>"
    )
    .unwrap();
    let shared = super::super::shared_strings::from_temp_file(temp).unwrap();
    let row = |number: u32, indices: &[u32]| {
        let cells: String = indices
            .iter()
            .map(|index| format!(r#"<c t="s"><v>{index}</v></c>"#))
            .collect();
        format!(r#"<row r="{number}">{cells}</row>"#)
    };
    let sheet = |rows: String| format!("<worksheet><sheetData>{rows}</sheetData></worksheet>");

    let stopped = walk_sheet(
        sheet(row(1, &[1]) + &row(2, &[0])).as_bytes(),
        "xl/worksheets/sheet1.xml",
        &no_styles(),
        &shared,
        false,
        RowBound::UNBOUNDED,
        |_| Err(parse_error("rows after a stopped consumer")),
    );
    assert!(stopped.is_err());
    let failed = walk_sheet(
        sheet(row(1, &[2, 9, 3])).as_bytes(),
        "xl/worksheets/sheet1.xml",
        &no_styles(),
        &shared,
        false,
        RowBound::UNBOUNDED,
        |_| Ok(()),
    );
    assert!(failed.is_err());

    let rows = walk(&row(1, &[3, 2, 1, 0]), &no_styles(), &shared);
    assert!(
        rows == vec![vec![
            Data::String("Zara".to_string()),
            Data::String("Omar".to_string()),
            Data::String(long),
            Data::String("Amina".to_string()),
        ]],
        "a walk after two abandoned ones resolved the wrong strings"
    );
}

mod cell_budgets;
mod cell_types;
mod empty_and_truncated;
mod formula_tally;
mod limit_tags;
mod load_charge;
mod row_placement;
mod support;
mod trailing_rows;
