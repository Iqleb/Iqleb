use crate::common::{
    core_fixture, no_staging_file_remains, run_between, stderr_of, stdout_of, write_file,
};
use crate::piping_support::{refusal_without_reading_stdin, CSV};

const REFUSED_SELECTOR: &str = "only applies to spreadsheet workbooks";

fn text_inputs() -> Vec<(&'static str, Vec<u8>, &'static str)> {
    vec![
        ("csv", CSV.as_bytes().to_vec(), "jsonl"),
        ("txt", b"a,b\n1,2\n".to_vec(), "jsonl"),
        ("md", b"# Title\n\nbody\n".to_vec(), "plain-text"),
        ("jsonl", b"{\"id\":1}\n{\"id\":2}\n".to_vec(), "csv"),
        (
            "parquet",
            std::fs::read(core_fixture("people.parquet")).unwrap(),
            "csv",
        ),
    ]
}

const INAPPLICABLE_SELECTORS: [(&str, &str); 4] = [
    ("--sheet", "1"),
    ("--sheet", "Sheet9"),
    ("--table", "users"),
    ("--page", "2"),
];

#[test]
fn an_inapplicable_selector_is_refused_when_writing_a_file_to_stdout() {
    let dir = tempfile::tempdir().unwrap();
    for (extension, bytes, to) in text_inputs() {
        let input = write_file(dir.path(), &format!("data.{extension}"), bytes);
        for (flag, value) in INAPPLICABLE_SELECTORS {
            let out = run_between(&["convert"], &input, &["--to", to, "-o", "-", flag, value]);
            assert_eq!(out.status.code(), Some(1), "{extension} {flag} {value}");
            assert!(out.stdout.is_empty(), "{extension} {flag} {value}");
            assert!(
                stderr_of(&out).contains(REFUSED_SELECTOR),
                "{extension} {flag} {value}: {}",
                stderr_of(&out)
            );
        }
    }
}

#[test]
fn an_inapplicable_selector_is_refused_before_stdin_is_read() {
    for (from, _, to) in text_inputs() {
        for (flag, value) in INAPPLICABLE_SELECTORS {
            let out = refusal_without_reading_stdin(
                &["convert", "-", "--from", from, "--to", to, flag, value],
                &[],
            );
            assert_eq!(out.status.code(), Some(1), "{from} {flag} {value}");
            assert!(out.stdout.is_empty(), "{from} {flag} {value}");
            let stderr = stderr_of(&out);
            assert!(
                stderr.contains(REFUSED_SELECTOR) && stderr.contains("standard input"),
                "{from} {flag} {value}: {stderr}"
            );
            assert!(!stderr.contains("standard-input"), "{stderr}");
        }
    }
}

#[test]
fn an_inapplicable_selector_is_refused_before_stdin_is_staged_to_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let destination = dir.path().join("out.jsonl");
    let occupied = write_file(dir.path(), "kept.jsonl", "keep\n");
    for (flag, value) in INAPPLICABLE_SELECTORS {
        for target in [&destination, &occupied] {
            let out = refusal_without_reading_stdin(
                &[
                    "convert",
                    "-",
                    "--from",
                    "csv",
                    "--to",
                    "jsonl",
                    "-o",
                    target.to_str().unwrap(),
                    "--overwrite",
                    flag,
                    value,
                ],
                &[],
            );
            assert_eq!(out.status.code(), Some(1), "{flag} {value}");
            assert!(out.stdout.is_empty(), "{flag} {value}");
            assert!(
                stderr_of(&out).contains(REFUSED_SELECTOR),
                "{}",
                stderr_of(&out)
            );
        }
    }
    assert!(!destination.exists());
    assert_eq!(std::fs::read_to_string(&occupied).unwrap(), "keep\n");
    assert!(no_staging_file_remains(dir.path()));
}

#[test]
fn a_valid_workbook_or_table_selector_still_streams_to_stdout() {
    let dir = tempfile::tempdir().unwrap();
    let book = dir.path().join("book.xlsx");
    let mut workbook = rust_xlsxwriter::Workbook::new();
    let sheet = workbook.add_worksheet().set_name("Summary").unwrap();
    sheet.write(0, 0, "id").unwrap();
    sheet.write(1, 0, 7).unwrap();
    workbook.save(&book).unwrap();
    let db = dir.path().join("people.db");
    rusqlite::Connection::open(&db)
        .unwrap()
        .execute_batch("CREATE TABLE users(id INTEGER); INSERT INTO users VALUES (9);")
        .unwrap();

    for (input, flag, value, expected) in [
        (&book, "--sheet", "Summary", "{\"id\":7}\n"),
        (&book, "--sheet", "0", "{\"id\":7}\n"),
        (&db, "--table", "users", "{\"id\":9}\n"),
    ] {
        let out = run_between(
            &["convert"],
            input,
            &["--to", "jsonl", "-o", "-", flag, value],
        );
        assert!(out.status.success(), "{flag} {value}: {}", stderr_of(&out));
        assert_eq!(stdout_of(&out), expected, "{flag} {value}");
    }
}
