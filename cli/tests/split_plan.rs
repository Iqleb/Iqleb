use crate::common;

use common::{run_in as run, stderr_of, stdout_of, write_file};
use serde_json::{json, Value};
use std::path::Path;

const TABLE: &str = "id,city\n1,Paris\n2,Aleppo\n3,Paris\n4,\n";

fn json_of(dir: &Path, args: &[&str]) -> Value {
    let output = run(dir, args);
    assert!(output.status.success(), "{}", stderr_of(&output));
    serde_json::from_str(&stdout_of(&output)).unwrap()
}

#[test]
fn the_json_preview_lists_what_a_conversion_writes() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "in.csv", TABLE);
    let split = ["--split-by", "city", "--json"];
    let plan = json_of(dir.path(), &[&["inspect", "in.csv"], &split[..]].concat());
    assert_eq!(
        plan["split"],
        json!({"rows": 4, "values": 3, "sheetLimit": 200, "tooManySheets": false, "sheets": [
            {"name": "Paris", "rows": 2, "followOn": false},
            {"name": "Aleppo", "rows": 1, "followOn": false},
            {"name": "(blank)", "rows": 1, "followOn": false},
        ]})
    );
    let written = json_of(
        dir.path(),
        &[&["convert", "in.csv", "--to", "xlsx"], &split[..]].concat(),
    );
    let sheets = written["results"][0]["sheets"].as_array().unwrap();
    for (planned, sheet) in plan["split"]["sheets"]
        .as_array()
        .unwrap()
        .iter()
        .zip(sheets)
    {
        assert_eq!(
            (&planned["name"], &planned["rows"]),
            (&sheet["name"], &sheet["rows"])
        );
    }
    assert_eq!(sheets.len(), 3);
    let plain = json_of(dir.path(), &["inspect", "in.csv", "--json"]);
    assert!(plain.get("split").is_none());
}

#[test]
fn the_text_preview_names_sheets_and_rows() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "in.csv", TABLE);
    let text = stdout_of(&run(dir.path(), &["inspect", "in.csv", "--split-rows=3"]));
    assert!(
        text.ends_with(
            "\nsplit (2 sheets):\n  Sheet1  3 rows\n  Sheet2  1 row (continues the sheet above)\n"
        ),
        "{text}"
    );
    let lines: String = (0..201).map(|n| format!("{n}\n")).collect();
    write_file(dir.path(), "many.csv", format!("k\n{lines}"));
    let text = stdout_of(&run(
        dir.path(),
        &["inspect", "many.csv", "--split-by", "k"],
    ));
    assert!(text.contains("split: more than 200 sheets"), "{text}");
}

#[test]
fn a_preview_that_cannot_be_made_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "in.csv", TABLE);
    write_file(dir.path(), "in.md", "# Title\n");
    write_file(dir.path(), "in.pdf", "%PDF-1.4");
    for (args, code, part) in [
        (&["in.csv", "--split-by", "town"][..], 1, "no column"),
        (&["in.md", "--split-by", "city"], 1, "no table to split"),
        (
            &["in.pdf", "--split-by", "city"],
            1,
            "already written one to a sheet",
        ),
        (
            &["in.csv", "--split-by", "city", "--split-rows"],
            2,
            "cannot be used with",
        ),
        (
            &["in.csv", "--list-sheets", "--split-rows"],
            2,
            "cannot be used with",
        ),
    ] {
        let output = run(dir.path(), &[&["inspect"], args].concat());
        let message = stderr_of(&output);
        assert_eq!(output.status.code(), Some(code), "{message}");
        assert!(message.contains(part), "{message}");
    }
}
