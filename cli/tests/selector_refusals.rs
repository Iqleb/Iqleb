use crate::common::{core_fixture, iqleb, run_between, stderr_of, stdout_of, write_file};
use rust_xlsxwriter::Workbook;
use std::path::Path;

fn two_page_pdf() -> &'static [u8] {
    b"%PDF-1.7\n\
1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
2 0 obj\n<< /Type /Pages /Kids [3 0 R 5 0 R] /Count 2 >>\nendobj\n\
3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R >>\nendobj\n\
4 0 obj\n<< /Length 44 >>\nstream\nBT /F1 12 Tf 1 0 0 1 72 720 Tm (First) Tj ET\nendstream\nendobj\n\
5 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 6 0 R >>\nendobj\n\
6 0 obj\n<< /Length 45 >>\nstream\nBT /F1 12 Tf 1 0 0 1 72 720 Tm (Second) Tj ET\nendstream\nendobj\n\
trailer << /Root 1 0 R >>\n%%EOF\n"
}

fn refuses(input: &Path, args: &[&str], expected: &[&str], outputs: &[&Path]) {
    let output = run_between(&["convert"], input, args);
    let stderr = stderr_of(&output);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    for needle in expected {
        assert!(stderr.contains(needle), "{stderr}");
    }
    for path in outputs {
        let written = path.is_file()
            || path
                .read_dir()
                .is_ok_and(|mut entries| entries.next().is_some());
        assert!(!written, "{} was written", path.display());
    }
}

#[test]
fn pdf_page_selectors_are_refused_with_the_every_page_message() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "two.pdf", two_page_pdf());
    for page in ["1", "9"] {
        let out = dir.path().join(format!("p{page}.docx"));
        refuses(
            &input,
            &["--to", "docx", "-o", out.to_str().unwrap(), "--page", page],
            &["converts every page"],
            &[&out],
        );
    }
}

#[test]
fn csv_sheet_and_table_selectors_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "a.csv", "a,b\n1,2\n");
    for (flag, value) in [("--sheet", "7"), ("--table", "users")] {
        let out = dir.path().join("e.jsonl");
        refuses(
            &input,
            &["--to", "jsonl", "-o", out.to_str().unwrap(), flag, value],
            &["only applies to spreadsheet workbooks"],
            &[&out],
        );
    }
    for flag in ["--sheet", "--table", "--page"] {
        refuses(
            &input,
            &[flag, "all"],
            &[
                "a --sheet, --table or --page selector only applies to spreadsheet workbooks",
                "SQLite databases (.db, .sqlite, .sqlite3, as '--table all')",
                "image files (.png, .jpg, .jpeg, .jfif, .bmp, .tif, .tiff,",
            ],
            &[&dir.path().join("a.parquet")],
        );
    }
}

#[test]
fn parquet_docx_and_markdown_selectors_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let parquet = core_fixture("people.parquet");
    let docx = write_file(dir.path(), "d.docx", "not read");
    let markdown = write_file(dir.path(), "n.md", "# Title\n");
    let cases: [(&Path, &str, &str, &str); 3] = [
        (&parquet, "csv", "--sheet", "3"),
        (&docx, "markdown", "--sheet", "Sheet9"),
        (&markdown, "docx", "--page", "4"),
    ];
    for (input, to, flag, value) in cases {
        refuses(
            input,
            &[
                "--to",
                to,
                "--output-dir",
                dir.path().join("out").to_str().unwrap(),
                flag,
                value,
            ],
            &["only applies to spreadsheet workbooks"],
            &[&dir.path().join("out")],
        );
    }
}

#[test]
fn inspect_refuses_selectors_for_inputs_with_nothing_to_select() {
    let dir = tempfile::tempdir().unwrap();
    let png = dir.path().join("one.png");
    image::RgbImage::new(4, 4).save(&png).unwrap();
    let cases = [
        (png, "3", "out of range"),
        (
            write_file(dir.path(), "two.pdf", two_page_pdf()),
            "1",
            "converts every page",
        ),
        (
            write_file(dir.path(), "a.csv", "a,b\n1,2\n"),
            "3",
            "only applies to",
        ),
    ];
    for (input, value, expected) in cases {
        let output = run_between(&["inspect"], &input, &["--sheet", value]);
        let stderr = stderr_of(&output);
        assert_eq!(output.status.code(), Some(1), "{stderr}");
        assert!(stderr.contains(expected), "{stderr}");
    }
}

#[test]
fn inspect_refusal_names_only_the_selectors_inspect_accepts() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "a.csv", "a,b\n1,2\n");
    let output = run_between(&["inspect"], &input, &["--sheet", "0"]);
    let stderr = stderr_of(&output);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains("a --sheet or --table selector only applies to"),
        "{stderr}"
    );
    assert!(!stderr.contains("--page"), "{stderr}");
    assert!(!stderr.contains("'--table all'"), "{stderr}");
}

#[test]
fn a_selector_in_a_mixed_batch_fails_only_the_input_it_cannot_select_from() {
    let dir = tempfile::tempdir().unwrap();
    let mut workbook = Workbook::new();
    workbook
        .add_worksheet()
        .set_name("Summary")
        .unwrap()
        .write(0, 0, "x")
        .unwrap();
    let book = dir.path().join("book.xlsx");
    workbook.save(&book).unwrap();
    let csv = write_file(dir.path(), "a.csv", "a,b\n1,2\n");
    let out = dir.path().join("m");

    let output = iqleb()
        .arg("convert")
        .arg(&book)
        .arg(&csv)
        .args(["--to", "jsonl", "--output-dir"])
        .arg(&out)
        .args(["--sheet", "Summary"])
        .output()
        .expect("run iqleb");
    let stderr = stderr_of(&output);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains("a.csv") && stderr.contains("only applies to"),
        "{stderr}"
    );
    assert!(out.join("book.jsonl").exists(), "{stderr}");
    assert!(!out.join("a.jsonl").exists(), "{stderr}");
}

#[test]
fn a_missing_sheet_refusal_stays_bounded_in_text_and_json() {
    let dir = tempfile::tempdir().unwrap();
    let mut workbook = Workbook::new();
    for i in 0..4000 {
        workbook
            .add_worksheet()
            .set_name(format!("Sheet{i:05}_{}", "x".repeat(20)))
            .unwrap();
    }
    let book = dir.path().join("many.xlsx");
    workbook.save(&book).unwrap();
    let out = dir.path().join("out.csv");

    for json in [false, true] {
        let mut command = iqleb();
        command
            .arg("convert")
            .arg(&book)
            .args(["--sheet", "nope", "--to", "csv", "-o"])
            .arg(&out);
        if json {
            command.arg("--json");
        }
        let output = command.output().expect("run iqleb");
        let stderr = format!("{}{}", stdout_of(&output), stderr_of(&output));
        assert_eq!(output.status.code(), Some(1), "{stderr}");
        assert!(output.stdout.len() + output.stderr.len() < 1200, "{stderr}");
        assert!(stderr.contains("and 3997 more"), "{stderr}");
        assert!(stderr.contains("--list-sheets"), "{stderr}");
    }
}

#[test]
fn a_pdf_table_selector_with_an_xlsx_target_says_the_workbook_holds_every_table() {
    let dir = tempfile::tempdir().unwrap();
    let pdf = core_fixture("pdf/rectangular-table.pdf");
    let out = dir.path().join("out");
    for table in ["p1-t1", "all"] {
        refuses(
            &pdf,
            &[
                "--to",
                "xlsx",
                "--output-dir",
                out.to_str().unwrap(),
                "--table",
                table,
            ],
            &["every detected table as a sheet of its own", "--to csv"],
            &[&out],
        );
        refuses(
            &pdf,
            &[
                "--to",
                "docx",
                "--output-dir",
                out.to_str().unwrap(),
                "--table",
                table,
            ],
            &["converts every page"],
            &[&out],
        );
    }
}
