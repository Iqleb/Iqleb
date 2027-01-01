use crate::common;
use crate::common::csv_text::sheet_csv as csv_of;

use common::schema_of;
use iqleb_core::{inspect, SheetSelector};
use std::path::{Path, PathBuf};

const WORKBOOKS: [&str; 4] = [
    "chart_first.xlsx",
    "charted.xlsx",
    "charted.xls",
    "charted.xlsb",
];
const DATA_CSV: &str = "month,sales\nJan,10\nFeb,20\nMar,15\n";

fn stage(dir: &Path, name: &str) -> PathBuf {
    let staged = dir.join(name);
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/chart-sheets")
            .join(name),
        &staged,
    )
    .expect("copy fixture");
    staged
}

#[test]
fn the_data_sheet_selected_by_name_converts_from_every_chart_workbook() {
    let dir = tempfile::tempdir().unwrap();
    for name in WORKBOOKS {
        let book = stage(dir.path(), name);
        let csv = csv_of(&book, Some(SheetSelector::Name("Data".into())));
        assert_eq!(csv.unwrap(), DATA_CSV, "{name}");
    }
}

#[test]
fn without_a_selector_the_first_worksheet_is_read_past_a_leading_chart_sheet() {
    let dir = tempfile::tempdir().unwrap();
    for name in WORKBOOKS {
        let book = stage(dir.path(), name);
        let info = inspect(&book, None).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(
            schema_of(&info),
            [
                ("month".to_string(), "string".to_string()),
                ("sales".to_string(), "integer".to_string()),
            ],
            "{name}"
        );
        assert_eq!(info.row_count, Some(3), "{name}");
        assert_eq!(info.sheet_names, ["Data"], "{name}");
        assert_eq!(iqleb_core::sheet_names(&book).unwrap(), ["Data"], "{name}");
        let csv = csv_of(&book, None).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(csv, DATA_CSV, "{name}");
        let csv = csv_of(&book, Some(SheetSelector::Index(1)));
        assert_eq!(csv.unwrap(), DATA_CSV, "{name}");
    }
}

#[test]
fn a_chart_sheet_selected_by_name_or_index_is_refused_as_a_chart_sheet() {
    let dir = tempfile::tempdir().unwrap();
    for name in WORKBOOKS {
        let book = stage(dir.path(), name);
        for selector in [
            SheetSelector::Name("Chart1".into()),
            SheetSelector::Index(0),
        ] {
            let error = inspect(&book, Some(&selector))
                .map(|info| schema_of(&info))
                .expect_err(name);
            assert_eq!(error.kind(), "empty-input", "{name} {selector:?}: {error}");
            assert!(
                error
                    .to_string()
                    .ends_with("sheet 'Chart1' is a chart sheet, which holds no cells."),
                "{name} {selector:?}: {error}"
            );
            let error = csv_of(&book, Some(selector.clone())).expect_err(name);
            assert_eq!(error.kind(), "empty-input", "{name} {selector:?}: {error}");
        }
    }
}
