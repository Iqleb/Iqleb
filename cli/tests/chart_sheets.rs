use crate::common::{core_fixture, outputs_named, run_on, run_on_two, stderr_of, stdout_of};
use serde_json::json;
use std::path::PathBuf;

const WORKBOOKS: [&str; 4] = [
    "chart_first.xlsx",
    "charted.xlsx",
    "charted.xls",
    "charted.xlsb",
];

fn fixture(name: &str) -> PathBuf {
    core_fixture("chart-sheets").join(name)
}

#[test]
fn sheet_all_converts_the_worksheet_and_leaves_the_chart_sheet_out() {
    for name in WORKBOOKS {
        let dir = tempfile::tempdir().unwrap();
        let output = run_on_two(
            &["convert", "--sheet", "all", "--to", "csv", "--output-dir"],
            dir.path(),
            fixture(name),
        );
        assert!(output.status.success(), "{name}: {}", stderr_of(&output));
        let data = format!("{}-Data.csv", name.split('.').next().unwrap());
        assert_eq!(outputs_named(dir.path(), "csv"), [data.as_str()], "{name}");
        assert_eq!(
            std::fs::read_to_string(dir.path().join(data)).unwrap(),
            "month,sales\nJan,10\nFeb,20\nMar,15\n",
            "{name}"
        );
    }
}

#[test]
fn list_sheets_marks_the_chart_sheet_and_keeps_every_index() {
    for name in WORKBOOKS {
        let listing = run_on(&["inspect", "--list-sheets", "--json"], fixture(name));
        assert!(listing.status.success(), "{name}: {}", stderr_of(&listing));
        let value: serde_json::Value = serde_json::from_slice(&listing.stdout).unwrap();
        assert_eq!(value["count"], 2, "{name}");
        assert_eq!(
            value["sheets"],
            json!([
                {"index": 0, "name": "Chart1", "kind": "chart"},
                {"index": 1, "name": "Data", "kind": "worksheet"},
            ]),
            "{name}"
        );
        assert_eq!(value["sheetNames"], json!(["Data"]), "{name}");

        let listing = run_on(&["inspect", "--list-sheets"], fixture(name));
        assert!(listing.status.success(), "{name}: {}", stderr_of(&listing));
        let text = stdout_of(&listing);
        for line in [
            "sheets (2):",
            "  index  name    kind",
            "  0      Chart1  chart",
            "  1      Data    worksheet",
        ] {
            assert!(text.lines().any(|row| row == line), "{name}: {text}");
        }
    }
}
