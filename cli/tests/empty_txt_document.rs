use crate::common::{run_in as run, run_with_stdin, stderr_of, stdout_of, write_file};

const BOM: &[u8] = b"\xef\xbb\xbf";

fn empty_txt_folders() -> impl Iterator<Item = tempfile::TempDir> {
    [&b""[..], BOM].into_iter().map(|content| {
        let dir = tempfile::tempdir().unwrap();
        write_file(dir.path(), "z.txt", content);
        dir
    })
}

#[test]
fn an_empty_txt_converts_to_an_empty_docx_or_markdown_file() {
    for dir in empty_txt_folders() {
        for to in ["docx", "markdown"] {
            let converted = run(dir.path(), &["convert", "z.txt", "--to", to]);
            let stderr = stderr_of(&converted);
            assert_eq!(converted.status.code(), Some(0), "{to}: {stderr}");
        }
        assert!(dir.path().join("z.docx").exists());
        assert_eq!(std::fs::read(dir.path().join("z.md")).unwrap(), b"");
    }
}

#[test]
fn an_empty_txt_without_a_target_converts_to_docx() {
    for dir in empty_txt_folders() {
        let converted = run(dir.path(), &["convert", "z.txt"]);
        let stderr = stderr_of(&converted);
        assert_eq!(converted.status.code(), Some(0), "{stderr}");
        assert!(!stderr.contains("no header row"), "{stderr}");
        assert!(dir.path().join("z.docx").exists());
        assert!(!dir.path().join("z.parquet").exists());
    }
}

#[test]
fn the_dry_run_of_an_empty_txt_plans_the_docx_the_real_run_writes() {
    for dir in empty_txt_folders() {
        let planned = run(dir.path(), &["convert", "z.txt", "--dry-run"]);
        let stdout = stdout_of(&planned);
        assert_eq!(planned.status.code(), Some(0), "{}", stderr_of(&planned));
        assert!(stdout.contains("z.docx (would convert)"), "{stdout}");
        assert!(!dir.path().join("z.docx").exists());
        let converted = run(dir.path(), &["convert", "z.txt"]);
        assert_eq!(
            converted.status.code(),
            Some(0),
            "{}",
            stderr_of(&converted)
        );
        assert!(dir.path().join("z.docx").exists());
    }
}

#[test]
fn inspecting_an_empty_txt_reports_an_empty_plain_text_document() {
    for dir in empty_txt_folders() {
        let inspected = run(dir.path(), &["inspect", "z.txt"]);
        let stdout = stdout_of(&inspected);
        assert_eq!(
            inspected.status.code(),
            Some(0),
            "{}",
            stderr_of(&inspected)
        );
        assert!(
            stdout.contains("semantic plain text inspection"),
            "{stdout}"
        );
        assert!(stdout.contains("text:     0 characters"), "{stdout}");
        assert!(!stdout.contains("delimited text"), "{stdout}");
    }
}

#[test]
fn an_empty_txt_converted_to_a_tabular_target_keeps_the_tabular_refusal() {
    for dir in empty_txt_folders() {
        for to in ["csv", "parquet", "jsonl"] {
            let converted = run(dir.path(), &["convert", "z.txt", "--to", to]);
            let stderr = stderr_of(&converted);
            assert_eq!(converted.status.code(), Some(1), "{to}: {stderr}");
            assert!(
                stderr.contains("'z.txt' contains no data to convert — no header row found."),
                "{to}: {stderr}"
            );
            assert!(dir.path().join("z.txt").exists());
            assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1, "{to}");
        }
    }
}

#[test]
fn a_whitespace_only_txt_keeps_its_one_row_table_and_still_converts_to_a_document() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "z.txt", "  \n\t\n\n");
    let csv = run(dir.path(), &["convert", "z.txt", "--to", "csv"]);
    assert_eq!(csv.status.code(), Some(0), "{}", stderr_of(&csv));
    assert!(stdout_of(&csv).contains("(1 row)"));
    let inspected = run(dir.path(), &["inspect", "z.txt"]);
    assert!(stdout_of(&inspected).contains("delimited text"));
    for (to, name) in [("docx", "z.docx"), ("markdown", "z.md")] {
        let converted = run(dir.path(), &["convert", "z.txt", "--to", to]);
        assert_eq!(
            converted.status.code(),
            Some(0),
            "{to}: {}",
            stderr_of(&converted)
        );
        assert!(dir.path().join(name).exists(), "{name}");
    }
}

#[test]
fn an_empty_txt_on_standard_input_converts_to_a_document_with_from_txt() {
    for content in [&b""[..], BOM] {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("piped.docx");
        let piped = run_with_stdin(
            &[
                "convert",
                "-",
                "--from",
                "txt",
                "--to",
                "docx",
                "-o",
                target.to_str().unwrap(),
            ],
            content,
        );
        assert_eq!(piped.status.code(), Some(0), "{}", stderr_of(&piped));
        assert!(target.exists());
        let refused = run_with_stdin(
            &[
                "convert",
                "-",
                "--from",
                "txt",
                "--to",
                "csv",
                "-o",
                dir.path().join("p.csv").to_str().unwrap(),
            ],
            content,
        );
        assert_eq!(refused.status.code(), Some(1));
        assert!(stderr_of(&refused).contains("no header row found"));
    }
}
