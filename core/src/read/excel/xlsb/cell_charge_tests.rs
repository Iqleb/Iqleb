use super::charge_tests::{package, record};
use super::*;

use crate::read::dimensions::LEGACY_BYTES_PER_CELL as BYTES_PER_CELL;

fn cell(kind: usize, column: u32) -> Vec<u8> {
    let mut body = column.to_le_bytes().to_vec();
    body.extend([0u8; 4]);
    match kind % 4 {
        0 => {
            body.extend(1.5f64.to_le_bytes());
            record(CELL_REAL, &body)
        }
        1 => {
            body.push(1);
            record(0x04, &body)
        }
        2 => {
            body.push(0);
            record(CELL_ERROR, &body)
        }
        _ => record(CELL_BLANK, &body),
    }
}

fn workbook(dir: &Path, rows: u32, columns: u32) -> std::path::PathBuf {
    let mut sheet = BEGIN_SHEET.to_vec();
    sheet.push(0);
    for row in 0..rows {
        sheet.extend(record(ROW_HEADER, &row.to_le_bytes()));
        for column in 0..columns {
            sheet.extend(cell((row + column) as usize, column));
        }
    }
    sheet.extend([0x92, 0x01, 0x00]);
    package(dir, &[("xl/worksheets/sheet1.bin", sheet)])
}

fn refused(result: Result<(Option<crate::claim::StagedTemp>, u64), Failure>) -> bool {
    matches!(result, Err(Failure::Refused(_)))
}

#[test]
fn a_mixed_sheet_is_charged_ninety_six_bytes_per_cell_at_n_and_four_n_cells() {
    for (rows, columns) in [(100, 10), (400, 10), (200, 20)] {
        let dir = tempfile::tempdir().unwrap();
        let path = workbook(dir.path(), rows, columns);
        let exact = u64::from(rows * columns) * BYTES_PER_CELL;
        assert!(!refused(normalize_io(&path, exact)), "{rows}x{columns}");
        assert!(refused(normalize_io(&path, exact - 32)), "{rows}x{columns}");
    }
}
