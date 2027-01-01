use crate::common::{run_in as run, stderr_of, stdout_of, write_file};
use crate::image_to_pdf::picture;
use crate::ods_namespace_prefixes::write_ods_content;
use rust_xlsxwriter::Workbook;
use std::path::{Path, PathBuf};

fn refused(dir: &Path, args: &[&str]) -> String {
    let output = run(dir, args);
    assert_eq!(output.status.code(), Some(1), "{args:?}");
    stderr_of(&output)
}

fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

fn workbook(dir: &Path, name: &str, sheets: [&str; 2]) -> PathBuf {
    let path = dir.join(name);
    let mut book = Workbook::new();
    for (index, sheet) in sheets.iter().enumerate() {
        let worksheet = book.add_worksheet();
        worksheet.set_name(*sheet).unwrap();
        worksheet.write_string(0, 0, format!("col{index}")).unwrap();
        worksheet.write_number(1, 0, index as f64).unwrap();
    }
    book.save(&path).unwrap();
    path
}

fn database(dir: &Path, tables: [&str; 2]) -> PathBuf {
    let path = dir.join("db.sqlite");
    let connection = rusqlite::Connection::open(&path).unwrap();
    for (index, table) in tables.iter().enumerate() {
        connection
            .execute_batch(&format!(
                "CREATE TABLE \"{table}\"(col{index} INTEGER); INSERT INTO \"{table}\" VALUES ({index});"
            ))
            .unwrap();
    }
    path
}

fn spreadsheet(dir: &Path, tables: [&str; 2]) -> PathBuf {
    let table = |index: usize, name: &str| {
        format!(
            r#"<table:table table:name="{name}"><table:table-row><table:table-cell office:value-type="string"><text:p>col{index}</text:p></table:table-cell></table:table-row><table:table-row><table:table-cell office:value-type="float" office:value="{index}"><text:p>{index}</text:p></table:table-cell></table:table-row></table:table>"#
        )
    };
    let content = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.2"><office:body><office:spreadsheet>{}{}</office:spreadsheet></office:body></office:document-content>"#,
        table(0, tables[0]),
        table(1, tables[1])
    );
    let path = dir.join("sheets.ods");
    write_ods_content(&path, content.as_bytes());
    path
}

#[test]
fn output_delimiter_is_refused_before_writing_for_document_and_image_targets() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "t.md", "# Title\n\nHello\n");
    picture(dir.path(), "i.png", 8, 8);
    assert!(run(
        dir.path(),
        &["convert", "t.md", "--to", "docx", "-o", "d.docx"]
    )
    .status
    .success());
    let cases: [(&str, &str, &str, &str); 10] = [
        ("t.md", "docx", "DOCX", "a.docx"),
        ("t.md", "plain-text", "PLAIN-TEXT", "a.txt"),
        ("d.docx", "markdown", "MARKDOWN", "a.md"),
        ("i.png", "pdf", "PDF", "a.pdf"),
        ("i.png", "jpeg", "JPG", "a.jpg"),
        ("i.png", "png", "PNG", "a.png"),
        ("i.png", "bmp", "BMP", "a.bmp"),
        ("i.png", "tiff", "TIFF", "a.tiff"),
        ("i.png", "webp", "WEBP", "a.webp"),
        ("i.png", "gif", "GIF", "a.gif"),
    ];
    for (input, to, label, out) in cases {
        let stderr = refused(
            dir.path(),
            &[
                "convert",
                input,
                "--to",
                to,
                "-o",
                out,
                "--output-delimiter",
                ";",
            ],
        );
        assert!(
            stderr.contains(&format!(
                "The output delimiter (--output-delimiter on the command line) cannot be configured for {label};"
            )),
            "{to}: {stderr}"
        );
        assert!(!dir.path().join(out).exists(), "{to} wrote {out}");
    }
}

#[test]
fn output_delimiter_with_an_inferred_document_target_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "t.md", "# Title\n\nHello\n");
    let stderr = refused(
        dir.path(),
        &["convert", "t.md", "-o", "a.docx", "--output-delimiter", ";"],
    );
    assert!(stderr.contains("The output delimiter (--output-delimiter on the command line) cannot be configured for DOCX"));
    assert!(!dir.path().join("a.docx").exists());
}

#[test]
fn output_delimiter_is_refused_once_for_a_sheet_all_run() {
    let dir = tempfile::tempdir().unwrap();
    workbook(dir.path(), "w.xlsx", ["A", "B"]);
    for selector in ["--sheet", "--table", "--page"] {
        let stderr = refused(
            dir.path(),
            &[
                "convert",
                "w.xlsx",
                selector,
                "all",
                "--to",
                "csv",
                "--output-dir",
                "out",
                "--output-delimiter",
                ";",
            ],
        );
        assert_eq!(
            stderr
                .matches("(--output-delimiter on the command line) cannot be configured")
                .count(),
            1,
            "{stderr}"
        );
        assert!(!stderr.contains("conversions failed"), "{stderr}");
        assert!(names_in(&dir.path().join("out")).is_empty());
    }
}

#[test]
fn output_delimiter_still_works_for_delimited_text() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "t.csv", "a,b\n1,2\n");
    let output = run(
        dir.path(),
        &[
            "convert",
            "t.csv",
            "--to",
            "delimited-text",
            "-o",
            "o.txt",
            "--output-delimiter",
            ";",
        ],
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(
        std::fs::read_to_string(dir.path().join("o.txt")).unwrap(),
        "a;b\n1;2\n"
    );
}

#[test]
fn invalid_option_values_name_the_option() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "t.csv", "a,b\n1,2\n");
    let cases: [(&[&str], &str); 6] = [
        (
            &["--delimiter", ",", "--quote", ",", "-o", "o.json"],
            "The delimiter and quote characters (--delimiter and --quote on the command line) must differ (both ',').",
        ),
        (
            &["--escape", "\"", "-o", "o.json"],
            "The quote and escape characters (--quote and --escape on the command line) must differ (both '\"').",
        ),
        (
            &["--delimiter", ";", "--comment", ";", "-o", "o.json"],
            "The delimiter and comment characters (--delimiter and --comment on the command line) must differ (both ';').",
        ),
        (
            &["--delimiter", "\\t", "--comment", "\\t", "-o", "o.json"],
            "The delimiter and comment characters (--delimiter and --comment on the command line) must differ (both '\\t').",
        ),
        (
            &["--comment", "\u{1}", "-o", "o.json"],
            "The comment character (--comment on the command line) cannot be a newline, carriage return, or control character.",
        ),
        (
            &["--delimiter", "\u{1}", "-o", "o.json"],
            "The delimiter character (--delimiter on the command line) cannot be a newline, carriage return, or control character.",
        ),
    ];
    for (flags, expected) in cases {
        let mut args = vec!["convert", "t.csv"];
        args.extend(flags);
        let stderr = refused(dir.path(), &args);
        assert!(stderr.contains(expected), "{flags:?}: {stderr}");
    }
}

#[test]
fn inspect_dialect_conflicts_name_both_options() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "t.csv", "a,b\n1,2\n");
    let stderr = refused(
        dir.path(),
        &["inspect", "t.csv", "--delimiter", ",", "--quote", ","],
    );
    assert!(stderr.contains("The delimiter and quote characters (--delimiter and --quote on the command line) must differ (both ',')."));
}

#[test]
fn a_bad_frame_number_names_the_flag_that_was_typed() {
    let dir = tempfile::tempdir().unwrap();
    picture(dir.path(), "i.png", 8, 8);
    for flag in ["--sheet", "--table"] {
        let stderr = refused(dir.path(), &["inspect", "i.png", flag, "abc"]);
        assert!(
            stderr.contains(&format!("{flag} 'abc' is not a valid frame number")),
            "{stderr}"
        );
        assert!(!stderr.contains("--page"), "{stderr}");
        assert!(!stderr.contains("'all'"), "{stderr}");
    }
    for flag in ["--sheet", "--table", "--page"] {
        let stderr = refused(
            dir.path(),
            &[
                "convert", "i.png", flag, "abc", "--to", "bmp", "-o", "o.bmp",
            ],
        );
        assert!(
            stderr.contains("'abc' is not a valid frame number") && stderr.contains("--page 0"),
            "{stderr}"
        );
    }
}

fn converted_names(dir: &Path, input: &Path, flag: &str, value: &str) -> Vec<String> {
    let out = dir.join("out");
    let _ = std::fs::remove_dir_all(&out);
    let output = run(
        dir,
        &[
            "convert",
            input.to_str().unwrap(),
            flag,
            value,
            "--to",
            "jsonl",
            "--output-dir",
            "out",
        ],
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    names_in(&out)
}

#[test]
fn an_exact_name_beats_the_all_keyword_in_workbooks_and_databases() {
    let dir = tempfile::tempdir().unwrap();
    let sheets = workbook(dir.path(), "book.xlsx", ["Summary", "All"]);
    let ods = spreadsheet(dir.path(), ["Summary", "ALL"]);
    let db = database(dir.path(), ["All", "t"]);
    for (input, flag, value, stem) in [
        (&sheets, "--sheet", "All", "book"),
        (&ods, "--sheet", "ALL", "sheets"),
        (&db, "--table", "All", "db"),
    ] {
        assert_eq!(
            converted_names(dir.path(), input, flag, value),
            vec![format!("{stem}.jsonl")],
            "{input:?} {value}"
        );
    }
    let picked = std::fs::read_to_string(dir.path().join("out/db.jsonl")).unwrap();
    assert_eq!(picked, "{\"col0\":0}\n");
}

#[test]
fn the_all_keyword_keeps_fanning_out_without_an_exact_name() {
    let dir = tempfile::tempdir().unwrap();
    let plain = workbook(dir.path(), "plain.xlsx", ["Summary", "Other"]);
    let lower = workbook(dir.path(), "lower.xlsx", ["Summary", "all"]);
    let db = database(dir.path(), ["All", "t"]);
    for (input, flag, value, expected) in [
        (
            &plain,
            "--sheet",
            "All",
            vec!["plain-Other.jsonl", "plain-Summary.jsonl"],
        ),
        (
            &plain,
            "--sheet",
            "ALL",
            vec!["plain-Other.jsonl", "plain-Summary.jsonl"],
        ),
        (
            &lower,
            "--sheet",
            "all",
            vec!["lower-Summary.jsonl", "lower-all.jsonl"],
        ),
        (
            &lower,
            "--sheet",
            "All",
            vec!["lower-Summary.jsonl", "lower-all.jsonl"],
        ),
        (&db, "--table", "all", vec!["db-All.jsonl", "db-t.jsonl"]),
        (&db, "--table", "ALL", vec!["db-All.jsonl", "db-t.jsonl"]),
    ] {
        assert_eq!(
            converted_names(dir.path(), input, flag, value),
            expected,
            "{input:?} {value}"
        );
    }
}

#[test]
fn inspect_prefers_an_exact_name_and_states_the_keyword_rule() {
    let dir = tempfile::tempdir().unwrap();
    let sheets = workbook(dir.path(), "book.xlsx", ["Summary", "All"]);
    let output = run(
        dir.path(),
        &[
            "inspect",
            sheets.to_str().unwrap(),
            "--sheet",
            "All",
            "--json",
        ],
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(stdout_of(&output).contains("col1"));
    let plain = workbook(dir.path(), "plain.xlsx", ["Summary", "Other"]);
    let stderr = refused(
        dir.path(),
        &["inspect", plain.to_str().unwrap(), "--sheet", "ALL"],
    );
    assert!(stderr.contains("in any letter case unless a sheet or table has exactly that name"));
}

#[test]
fn the_exact_name_is_used_for_every_input_once_one_typed_input_has_it() {
    for order in [["named", "plain"], ["plain", "named"]] {
        let dir = tempfile::tempdir().unwrap();
        workbook(dir.path(), "named.xlsx", ["Summary", "All"]);
        workbook(dir.path(), "plain.xlsx", ["Summary", "Other"]);
        let first = format!("{}.xlsx", order[0]);
        let second = format!("{}.xlsx", order[1]);
        let output = run(
            dir.path(),
            &[
                "convert",
                &first,
                &second,
                "--sheet",
                "All",
                "--to",
                "csv",
                "--output-dir",
                "o",
            ],
        );
        let stderr = stderr_of(&output);
        assert_eq!(output.status.code(), Some(1), "{order:?}: {stderr}");
        assert!(
            stderr.contains("Sheet 'All' not found"),
            "{order:?}: {stderr}"
        );
        assert!(
            stderr.contains("1 of 2 conversions failed."),
            "{order:?}: {stderr}"
        );
        assert_eq!(names_in(&dir.path().join("o")), ["named.csv"], "{order:?}");
    }
}
