use crate::common::{iqleb, run_on, run_on_two, run_with_stdin, stderr_of, write_file};

const FORMATS: &[(&str, &str)] = &[
    ("csv", "json"),
    ("tsv", "json"),
    ("psv", "json"),
    ("json", "csv"),
    ("jsonl", "csv"),
    ("ndjson", "csv"),
    ("xlsx", "json"),
    ("xlsm", "json"),
    ("xls", "json"),
    ("xlsb", "json"),
    ("ods", "json"),
    ("parquet", "json"),
    ("avro", "json"),
    ("orc", "json"),
    ("arrow", "json"),
    ("feather", "json"),
    ("db", "json"),
    ("sqlite", "json"),
    ("docx", "markdown"),
    ("pdf", "docx"),
    ("png", "jpeg"),
    ("jpg", "png"),
    ("gif", "png"),
    ("webp", "png"),
    ("bmp", "png"),
    ("tiff", "png"),
];

fn refused(stderr: &str, name: &str) -> bool {
    stderr.contains(&format!("'{name}' contains no data to convert"))
}

#[test]
fn a_zero_byte_input_of_every_format_is_refused_by_convert_inspect_and_stdin() {
    for (extension, to) in FORMATS {
        let dir = tempfile::tempdir().unwrap();
        let name = format!("zero.{extension}");
        let input = write_file(dir.path(), &name, []);
        let out = dir.path().join("out");

        let convert = run_on_two(&["convert", "--to", to, "--output-dir"], &out, &input);
        let stderr = stderr_of(&convert);
        assert_eq!(convert.status.code(), Some(1), "{extension}: {stderr}");
        assert!(
            refused(&stderr, &input.display().to_string()),
            "{extension}: {stderr}"
        );
        assert!(!out.exists(), "{extension} wrote an output directory");

        let inspect = run_on(&["inspect"], &input);
        let stderr = stderr_of(&inspect);
        assert_eq!(inspect.status.code(), Some(1), "{extension}: {stderr}");
        assert!(
            refused(&stderr, &input.display().to_string()),
            "{extension}: {stderr}"
        );

        let target = dir.path().join(format!("piped.{to}"));
        let piped = run_with_stdin(
            &[
                "convert",
                "-",
                "--from",
                extension,
                "--to",
                to,
                "-o",
                target.to_str().unwrap(),
            ],
            [],
        );
        let stderr = stderr_of(&piped);
        assert_eq!(piped.status.code(), Some(1), "{extension}: {stderr}");
        assert!(
            stderr.contains("contains no data to convert"),
            "{extension}: {stderr}"
        );
        assert!(!target.exists(), "{extension} wrote a piped output");
    }
}

#[test]
fn a_batch_of_zero_byte_files_refuses_each_and_exits_one() {
    let dir = tempfile::tempdir().unwrap();
    let first = write_file(dir.path(), "a.parquet", []);
    let second = write_file(dir.path(), "b.xlsx", []);
    let out = dir.path().join("out");
    let batch = iqleb()
        .args(["convert", "--to", "json", "--output-dir"])
        .arg(&out)
        .arg(&first)
        .arg(&second)
        .output()
        .unwrap();
    let stderr = stderr_of(&batch);
    assert_eq!(batch.status.code(), Some(1), "{stderr}");
    assert!(refused(&stderr, &first.display().to_string()), "{stderr}");
    assert!(refused(&stderr, &second.display().to_string()), "{stderr}");
}

#[test]
fn a_zero_byte_input_json_error_names_the_empty_input_kind() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "zero.parquet", []);
    let convert = run_on_two(
        &["convert", "--json", "--to", "json", "--output-dir"],
        dir.path().join("out"),
        &input,
    );
    let combined = format!(
        "{}{}",
        crate::common::stdout_of(&convert),
        stderr_of(&convert)
    );
    assert_eq!(convert.status.code(), Some(1), "{combined}");
    assert!(combined.contains("empty-input"), "{combined}");
}

#[test]
fn a_zero_byte_markdown_file_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "zero.md", []);
    let output = dir.path().join("zero.docx");
    let converted = run_on_two(&["convert", "--to", "docx", "-o"], &output, &input);
    assert!(converted.status.success(), "{}", stderr_of(&converted));
    assert!(output.exists());
}

#[test]
fn a_zero_byte_input_converted_to_stdout_is_refused_with_nothing_written() {
    for (extension, to) in [("parquet", "csv"), ("xlsx", "csv")] {
        let dir = tempfile::tempdir().unwrap();
        let input = write_file(dir.path(), &format!("zero.{extension}"), []);
        let converted = run_on(&["convert", "--to", to, "-o", "-"], &input);
        let stderr = stderr_of(&converted);
        assert_eq!(converted.status.code(), Some(1), "{extension}: {stderr}");
        assert!(refused(&stderr, &input.display().to_string()), "{stderr}");
        assert!(converted.stdout.is_empty(), "{extension} wrote to stdout");
    }
}

#[test]
fn a_zero_byte_workbook_is_refused_by_sheet_listing_and_sheet_all() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "zero.xlsx", []);
    let out = dir.path().join("out");

    let listed = run_on(&["inspect", "--list-sheets"], &input);
    let stderr = stderr_of(&listed);
    assert_eq!(listed.status.code(), Some(1), "{stderr}");
    assert!(refused(&stderr, &input.display().to_string()), "{stderr}");

    let converted = run_on_two(
        &["convert", "--to", "csv", "--sheet", "all", "--output-dir"],
        &out,
        &input,
    );
    let stderr = stderr_of(&converted);
    assert_eq!(converted.status.code(), Some(1), "{stderr}");
    assert!(refused(&stderr, &input.display().to_string()), "{stderr}");
    assert!(!out.exists());
}
