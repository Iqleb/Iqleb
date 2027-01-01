use crate::common::{core_fixture, run_between, run_with_stdin, stderr_of, stdout_of, write_file};
use crate::piping_support::CSV;

#[test]
fn stdin_to_stdout_is_the_roadmap_example() {
    let out = run_with_stdin(&["convert", "-", "--from", "csv", "--to", "jsonl"], CSV);
    assert!(out.status.success(), "stderr: {}", stderr_of(&out));
    assert_eq!(
        stdout_of(&out),
        "{\"id\":1,\"name\":\"Amina\"}\n{\"id\":2,\"name\":\"Omar\"}\n"
    );
    assert!(
        stderr_of(&out).contains("standard input → stdout"),
        "summary on stderr: {}",
        stderr_of(&out)
    );
}

#[test]
fn file_to_stdout_with_dash_output() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "people.csv", CSV);

    let out = run_between(&["convert"], &csv, &["--to", "jsonl", "-o", "-"]);

    assert!(out.status.success(), "stderr: {}", stderr_of(&out));
    assert_eq!(
        stdout_of(&out),
        "{\"id\":1,\"name\":\"Amina\"}\n{\"id\":2,\"name\":\"Omar\"}\n"
    );
    assert_eq!(
        stderr_of(&out),
        format!("{} → stdout (2 rows)\n", csv.display())
    );
    assert!(!dir.path().join("people.jsonl").exists());
}

#[test]
fn skip_existing_is_still_rejected_for_stdout() {
    let out = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "csv",
            "--to",
            "jsonl",
            "--skip-existing",
        ],
        CSV,
    );

    assert!(!out.status.success());
    assert!(
        stderr_of(&out).contains("can't be combined with writing to stdout"),
        "message: {}",
        stderr_of(&out)
    );
}

#[test]
fn parquet_to_stdout_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "people.csv", CSV);

    let out = run_between(&["convert"], &csv, &["--to", "parquet", "-o", "-"]);

    assert!(!out.status.success());
    assert!(
        stderr_of(&out).contains("needs a seekable file"),
        "message: {}",
        stderr_of(&out)
    );
    assert!(stdout_of(&out).is_empty(), "nothing written to stdout");
}

fn numbers_then_text() -> String {
    let numbers: String = (0..10_001).map(|i| format!("{i}\n")).collect();
    format!("n\n{numbers}boom\n")
}

#[test]
fn late_conflict_to_stdout_errors_with_a_hint() {
    let out = run_with_stdin(
        &["convert", "-", "--from", "csv", "--to", "jsonl"],
        numbers_then_text(),
    );
    assert!(!out.status.success());
    assert!(
        stderr_of(&out).contains("--all-strings"),
        "hint should mention --all-strings: {}",
        stderr_of(&out)
    );
}

#[test]
fn all_strings_lets_a_messy_stream_through() {
    let out = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "csv",
            "--to",
            "jsonl",
            "--all-strings",
        ],
        numbers_then_text(),
    );
    assert!(out.status.success(), "stderr: {}", stderr_of(&out));
    let stdout = stdout_of(&out);
    assert!(
        stdout.starts_with("{\"n\":\"0\"}\n"),
        "n is text: {}",
        &stdout[..12]
    );
    assert!(stdout.trim_end().ends_with("{\"n\":\"boom\"}"));
}

#[test]
fn an_impossible_sampled_date_converts_to_stdout_as_text() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(
        dir.path(),
        "orders.csv",
        "id,shipped,created\n1,0000-00-00,2024-01-01 10:00:00\n2,2024-01-02,2024-01-01 11:00:00\n",
    );

    let out = run_between(&["convert"], &csv, &["--to", "tsv", "-o", "-"]);

    assert!(out.status.success(), "stderr: {}", stderr_of(&out));
    assert!(stdout_of(&out).contains("0000-00-00"));
    assert!(!stderr_of(&out).contains("inference sample"));
}

#[test]
fn pdf_tables_to_standard_output_are_refused_with_the_way_out() {
    let pdf = core_fixture("pdf/rectangular-table.pdf");
    let bytes = std::fs::read(&pdf).unwrap();
    for to in ["csv", "jsonl"] {
        for out in [
            run_between(&["convert"], &pdf, &["--to", to, "-o", "-"]),
            run_with_stdin(&["convert", "-", "--from", "pdf", "--to", to], &bytes),
        ] {
            assert_eq!(out.status.code(), Some(1));
            assert!(out.stdout.is_empty());
            assert_eq!(
                stderr_of(&out).trim_end(),
                format!("PDF tables can't be written to standard output. Write them to a file with -o, such as -o tables.{to}.")
            );
        }
    }
}

#[test]
fn pdf_text_to_standard_output_and_piped_pdf_tables_to_a_file_convert() {
    let dir = tempfile::tempdir().unwrap();
    let pdf = core_fixture("pdf/rectangular-table.pdf");
    let text = run_between(&["convert"], &pdf, &["--to", "plain-text", "-o", "-"]);
    assert!(text.status.success(), "{}", stderr_of(&text));
    assert!(!text.stdout.is_empty());

    let csv = dir.path().join("tables.csv");
    let piped = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "pdf",
            "--to",
            "csv",
            "-o",
            csv.to_str().unwrap(),
        ],
        std::fs::read(&pdf).unwrap(),
    );
    assert!(piped.status.success(), "{}", stderr_of(&piped));
    assert!(csv.is_file());
}
