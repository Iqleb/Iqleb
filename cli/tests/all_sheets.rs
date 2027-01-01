use crate::common::{
    iqleb, merges_case, outputs_named, run_between, run_on, run_on_last, stderr_of, stdout_of,
    write_file,
};
use rust_xlsxwriter::Workbook;
use std::path::{Path, PathBuf};

fn build_one_sheet_workbook(dir: &Path, file_name: &str) -> PathBuf {
    let path = dir.join(file_name);
    let mut workbook = Workbook::new();

    let people = workbook.add_worksheet().set_name("people").unwrap();
    people.write_string(0, 0, "id").unwrap();
    people.write_number(1, 0, 1.0).unwrap();

    workbook.save(&path).unwrap();
    path
}

fn build_two_sheet_workbook(dir: &Path) -> PathBuf {
    let path = dir.join("book.xlsx");
    let mut workbook = Workbook::new();

    let people = workbook.add_worksheet().set_name("people").unwrap();
    people.write_string(0, 0, "id").unwrap();
    people.write_string(0, 1, "name").unwrap();
    for row in 0..3u32 {
        people.write_number(row + 1, 0, (row + 1) as f64).unwrap();
        people.write_string(row + 1, 1, format!("p{row}")).unwrap();
    }

    let notes = workbook.add_worksheet().set_name("notes").unwrap();
    notes.write_string(0, 0, "note").unwrap();
    notes.write_string(1, 0, "hello").unwrap();
    notes.write_string(2, 0, "world").unwrap();

    workbook.save(&path).unwrap();
    path
}

#[test]
fn selected_inputs_survive_sheet_fanout_conflicts() {
    for jobs in ["1", "4"] {
        let dir = tempfile::tempdir().unwrap();
        let book = build_two_sheet_workbook(dir.path());
        let victim = write_file(dir.path(), "book-people.csv", "id,name\n999,original\n");
        let before = std::fs::read(&book).unwrap();
        let result = iqleb()
            .args([
                "convert", "--sheet", "all", "--to", "csv", "--json", "--jobs", jobs,
            ])
            .args([&book, &victim])
            .output()
            .unwrap();
        assert_eq!(std::fs::read(&book).unwrap(), before);
        assert_eq!(std::fs::read(&victim).unwrap(), b"id,name\n999,original\n");
        assert!(!dir.path().join("book-notes.csv").exists());
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
        assert!(stderr_of(&result).contains("would overwrite selected input"));
    }
}

#[test]
fn all_sheets_writes_one_output_per_sheet() {
    let dir = tempfile::tempdir().expect("tempdir");
    let book = build_two_sheet_workbook(dir.path());

    let output = run_between(&["convert"], &book, &["--sheet", "all", "--to", "csv"]);

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let people = dir.path().join("book-people.csv");
    let notes = dir.path().join("book-notes.csv");
    assert!(people.is_file(), "book-people.csv should exist");
    assert!(notes.is_file(), "book-notes.csv should exist");
    assert_eq!(
        std::fs::read_to_string(&people).unwrap(),
        "id,name\n1,p0\n2,p1\n3,p2\n"
    );
    assert_eq!(
        std::fs::read_to_string(&notes).unwrap(),
        "note\nhello\nworld\n"
    );

    let stdout = stdout_of(&output);
    assert!(stdout.contains("2 sheets converted"), "summary: {stdout}");
}

#[test]
fn all_sheets_converts_a_workbook_with_many_sheets_and_skips_the_empty_one() {
    let dir = tempfile::tempdir().expect("tempdir");
    let book = dir.path().join("wide.xlsx");
    let mut workbook = Workbook::new();
    for index in 0..80u32 {
        let sheet = workbook
            .add_worksheet()
            .set_name(format!("S{index}"))
            .unwrap();
        if index != 40 {
            sheet.write_string(0, 0, "n").unwrap();
            sheet.write_number(1, 0, f64::from(index)).unwrap();
        }
    }
    workbook.save(&book).unwrap();

    let output = run_on(&["convert", "--sheet", "all", "--to", "csv"], &book);

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert!(
        stdout_of(&output).contains("79 sheets converted, 1 skipped"),
        "stdout: {}",
        stdout_of(&output)
    );
    for index in (0..80u32).filter(|index| *index != 40) {
        let csv = dir.path().join(format!("wide-S{index}.csv"));
        assert_eq!(
            std::fs::read_to_string(csv).unwrap(),
            format!("n\n{index}\n")
        );
    }
    assert!(!dir.path().join("wide-S40.csv").exists());
}

#[test]
fn all_sheets_summary_separates_converted_and_skipped_sheets() {
    let dir = tempfile::tempdir().expect("tempdir");
    let book = build_two_sheet_workbook(dir.path());
    std::fs::write(dir.path().join("book-people.csv"), b"sentinel").unwrap();

    let output = run_on(
        &[
            "convert",
            "--sheet",
            "all",
            "--to",
            "csv",
            "--skip-existing",
        ],
        &book,
    );

    assert!(output.status.success(), "{}", stderr_of(&output));
    let stdout = stdout_of(&output);
    assert!(
        stdout.contains("1 sheet converted, 1 skipped"),
        "stdout: {stdout}"
    );
    assert!(!stdout.contains("2 sheets converted"), "stdout: {stdout}");
}

#[test]
fn all_sheets_uses_decoded_names_for_outputs_and_selection() {
    let dir = tempfile::tempdir().unwrap();
    let book = dir.path().join("escaped.xlsx");
    let mut workbook = Workbook::new();
    for (name, value) in [("R&D", 7.0), ("&amp;", 8.0)] {
        let sheet = workbook.add_worksheet().set_name(name).unwrap();
        sheet.write_string(0, 0, "id").unwrap();
        sheet.write_number(1, 0, value).unwrap();
    }
    workbook.save(&book).unwrap();
    let source = std::fs::read(&book).unwrap();

    let output = run_on(&["convert", "--sheet", "all", "--to", "csv"], &book);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(std::fs::read(&book).unwrap(), source);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("escaped-R&D.csv")).unwrap(),
        "id\n7\n"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("escaped-&amp;.csv")).unwrap(),
        "id\n8\n"
    );
    assert!(!dir.path().join("escaped-R&amp;D.csv").exists());
}

#[test]
fn all_sheets_honors_output_dir() {
    let dir = tempfile::tempdir().expect("tempdir");
    let book = build_two_sheet_workbook(dir.path());
    let out = dir.path().join("out");

    let output = run_on_last(
        &["convert"],
        &book,
        &["--sheet", "all", "--to", "csv", "--output-dir"],
        &out,
    );

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert!(out.join("book-people.csv").is_file());
    assert!(out.join("book-notes.csv").is_file());
    assert!(!dir.path().join("book-people.csv").exists());
    assert!(!dir.path().join("book-notes.csv").exists());
}

#[test]
fn all_sheets_rejects_output_flag() {
    let dir = tempfile::tempdir().expect("tempdir");
    let book = build_two_sheet_workbook(dir.path());

    let output = run_on_last(
        &["convert"],
        &book,
        &["--sheet", "all", "-o"],
        dir.path().join("out.parquet"),
    );

    assert!(!output.status.success());
    assert!(
        stderr_of(&output).contains("one file per sheet"),
        "message should explain the -o conflict: {}",
        stderr_of(&output)
    );
}

// Fanout plans through the same guard the plain batch uses, so two workbooks
// whose file names differ only by case collide once their sheets land in one
// --output-dir. The workbooks sit in separate directories because on a
// case-insensitive filesystem they could not otherwise coexist.
#[test]
fn all_sheets_rejects_outputs_that_differ_only_by_case() {
    let dir = tempfile::tempdir().expect("tempdir");
    let lower = dir.path().join("lower");
    let upper = dir.path().join("upper");
    let out = dir.path().join("out");
    for path in [&lower, &upper, &out] {
        std::fs::create_dir(path).expect("create directory");
    }
    let merges = merges_case(&out);
    let a = build_one_sheet_workbook(&lower, "book.xlsx");
    let b = build_one_sheet_workbook(&upper, "BOOK.xlsx");

    let output = iqleb()
        .args(["convert", "--sheet", "all", "--to", "csv", "--output-dir"])
        .arg(&out)
        .args([&a, &b])
        .output()
        .expect("run iqleb");

    if merges {
        assert!(
            !output.status.success(),
            "one destination for two sheets must be refused: {}",
            stdout_of(&output)
        );
        assert!(stderr_of(&output).contains("would both write"));
        assert_eq!(
            outputs_named(&out, "csv"),
            Vec::<String>::new(),
            "the batch is refused before anything is written"
        );
    } else {
        assert!(output.status.success(), "stderr: {}", stderr_of(&output));
        assert_eq!(
            outputs_named(&out, "csv"),
            vec!["BOOK-people.csv", "book-people.csv"]
        );
    }
}

#[test]
fn all_sheets_json_reports_output_compression_conflicts() {
    let dir = tempfile::tempdir().expect("tempdir");
    let book = build_two_sheet_workbook(dir.path());

    let output = run_between(
        &["convert"],
        &book,
        &[
            "--sheet",
            "all",
            "--to",
            "parquet",
            "--output-compression",
            "gzip",
            "--json",
        ],
    );

    assert!(!output.status.success());
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).expect(
        "stdout should be valid JSON even when every sheet's --output-compression conflicts",
    );
    assert_eq!(value["total"], 2);
    assert_eq!(value["failed"], 2);
    assert_eq!(value["converted"], 0);
    let results = value["results"].as_array().expect("results array");
    assert_eq!(results.len(), 2);
    for result in results {
        assert_eq!(result["status"], "failed");
        assert!(
            result["error"]
                .as_str()
                .unwrap()
                .contains("only applies to tabular text outputs"),
            "error should explain the compression conflict: {result}"
        );
    }
    assert_eq!(stderr_of(&output).trim(), "2 of 2 conversions failed.");
}

fn build_default_sheets_workbook(dir: &Path) -> PathBuf {
    let path = dir.join("book.xlsx");
    let mut workbook = Workbook::new();
    let first = workbook.add_worksheet().set_name("Sheet1").unwrap();
    first.write_string(0, 0, "id").unwrap();
    first.write_number(1, 0, 1.0).unwrap();
    workbook.add_worksheet().set_name("Sheet2").unwrap();
    workbook.add_worksheet().set_name("Sheet3").unwrap();
    workbook.save(&path).unwrap();
    path
}

#[test]
fn all_sheets_skips_blank_sheets_and_exits_zero() {
    let dir = tempfile::tempdir().unwrap();
    let book = build_default_sheets_workbook(dir.path());
    let output = run_on(&["convert", "--sheet", "all", "--to", "csv"], &book);
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert!(dir.path().join("book-Sheet1.csv").is_file());
    assert!(!dir.path().join("book-Sheet2.csv").exists());
    assert!(!dir.path().join("book-Sheet3.csv").exists());
    let stdout = stdout_of(&output);
    assert!(stdout.contains("sheet 'Sheet2' skipped: empty"), "{stdout}");
    assert!(stdout.contains("sheet 'Sheet3' skipped: empty"), "{stdout}");
    assert!(stdout.contains("1 sheet converted, 2 skipped"), "{stdout}");
    assert!(stderr_of(&output).is_empty());
}

#[test]
fn all_sheets_json_reports_blank_sheets_as_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let book = build_default_sheets_workbook(dir.path());
    let output = run_on(
        &["convert", "--sheet", "all", "--to", "csv", "--json"],
        &book,
    );
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["converted"], 1);
    assert_eq!(value["skipped"], 2);
    assert_eq!(value["failed"], 0);
    let skipped: Vec<_> = value["results"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|result| result["status"] == "skipped")
        .collect();
    assert_eq!(skipped.len(), 2);
    for result in skipped {
        assert!(result["reason"].as_str().unwrap().contains("is empty"));
    }
}

#[test]
fn explicit_blank_sheet_still_fails() {
    let dir = tempfile::tempdir().unwrap();
    let book = build_default_sheets_workbook(dir.path());
    let output = run_on(&["convert", "--sheet", "Sheet2", "--to", "csv"], &book);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr_of(&output).contains("sheet 'Sheet2' is empty"));
    assert!(!dir.path().join("book-Sheet2.csv").exists());
}

#[test]
fn blank_sheet_skip_does_not_hide_a_real_failure() {
    let dir = tempfile::tempdir().unwrap();
    let book = build_default_sheets_workbook(dir.path());
    let broken = write_file(dir.path(), "broken.xlsx", "not a workbook");
    let output = iqleb()
        .args(["convert", "--sheet", "all", "--to", "csv"])
        .args([&book, &broken])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(dir.path().join("book-Sheet1.csv").is_file());
    assert!(stderr_of(&output).contains("1 of 4 conversions failed."));
}

#[cfg(windows)]
fn unpaired_names() -> [std::ffi::OsString; 2] {
    use std::os::windows::ffi::OsStringExt;
    [0xD800u16, 0xD801].map(|surrogate| {
        let name: Vec<u16> = "book-"
            .encode_utf16()
            .chain([surrogate])
            .chain(".xlsx".encode_utf16())
            .collect();
        std::ffi::OsString::from_wide(&name)
    })
}

#[cfg(target_os = "linux")]
fn unpaired_names() -> [std::ffi::OsString; 2] {
    use std::os::unix::ffi::OsStringExt;
    [&b"book-\x80.xlsx"[..], b"book-\x81.xlsx"]
        .map(|name| std::ffi::OsString::from_vec(name.to_vec()))
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
fn native_workbook_names_do_not_collapse() {
    let dir = tempfile::tempdir().unwrap();
    let template = build_one_sheet_workbook(dir.path(), "template.xlsx");
    let inputs = unpaired_names().map(|name| {
        let input = dir.path().join(name);
        std::fs::copy(&template, &input).unwrap();
        input
    });
    let output = iqleb()
        .args(["convert", "--sheet", "all", "--to", "csv"])
        .args(&inputs)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", stderr_of(&output));
    for input in &inputs {
        let mut stem = input.file_stem().unwrap().to_os_string();
        stem.push("-people.csv");
        assert_eq!(
            std::fs::read_to_string(dir.path().join(stem)).unwrap(),
            "id
1
"
        );
    }
}

#[test]
fn all_sheets_rejects_unsupported_target_once_at_planning() {
    let dir = tempfile::tempdir().expect("tempdir");
    let book = build_two_sheet_workbook(dir.path());

    let output = run_between(
        &["convert"],
        &book,
        &["--sheet", "all", "--to", "png", "--json"],
    );

    assert!(!output.status.success());
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).expect("JSON on stdout");
    assert_eq!(value["total"], 1);
    assert_eq!(value["failed"], 1);
    assert_eq!(value["converted"], 0);
    assert_eq!(value["results"].as_array().expect("results").len(), 1);
    assert_eq!(stderr_of(&output).trim(), "1 of 1 conversions failed.");
    assert!(outputs_named(dir.path(), "png").is_empty());
}
