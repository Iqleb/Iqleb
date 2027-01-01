use crate::common::{
    inspect_json, iqleb, no_staging_file_remains, run_on, run_on_two, stderr_of, write_file,
};
use rusqlite::Connection;
use rust_xlsxwriter::Workbook;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const CSV: &str = "id,name\n1,Amina\n2,Omar\n";

fn assert_values(path: &Path, expected: Value) {
    let inspected = inspect_json(path);
    assert_eq!(inspected["rowCount"], expected.as_array().unwrap().len());
    assert_eq!(inspected["sample"], expected, "{}", path.display());
}

#[test]
fn batch_output_compression_uses_canonical_suffixes_and_preserves_values() {
    let dir = tempfile::tempdir().expect("tempdir");
    let csv = write_file(dir.path(), "a.csv", CSV);
    let tsv = write_file(dir.path(), "b.tsv", "id\tname\n1\tAmina\n2\tOmar\n");

    for (codec, suffix) in [
        ("none", ""),
        ("gzip", ".gz"),
        ("zstd", ".zst"),
        ("bzip2", ".bz2"),
        ("xz", ".xz"),
        ("lzma", ".lzma"),
    ] {
        let output_dir = dir.path().join(codec);
        let output = iqleb()
            .args([
                "convert",
                "--to",
                "jsonl",
                "--output-dir",
                output_dir.to_str().unwrap(),
                "--output-compression",
                codec,
            ])
            .args([&csv, &tsv])
            .output()
            .expect("run compressed batch conversion");
        assert!(output.status.success(), "{codec}: {}", stderr_of(&output));

        for name in ["a", "b"] {
            let path = output_dir.join(format!("{name}.jsonl{suffix}"));
            assert!(path.is_file(), "{codec}: {} should exist", path.display());
            assert_values(&path, json!([["1", "Amina"], ["2", "Omar"]]));
        }

        let text_dir = dir.path().join(format!("{codec}-text"));
        let text_output = run_on(
            &[
                "convert",
                "--to",
                "csv",
                "--output-dir",
                text_dir.to_str().unwrap(),
                "--output-compression",
                codec,
            ],
            &tsv,
        );
        assert!(
            text_output.status.success(),
            "{codec} csv: {}",
            stderr_of(&text_output)
        );
        let text_path = text_dir.join(format!("b.csv{suffix}"));
        assert!(
            text_path.is_file(),
            "{codec}: {} should exist",
            text_path.display()
        );
        assert_values(&text_path, json!([["1", "Amina"], ["2", "Omar"]]));
    }
}

#[test]
fn lzma_delimited_text_output_completes_instead_of_aborting() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = write_file(dir.path(), "seed.json", "[{\"id\":1,\"name\":\"Amina\"}]");

    for to in ["csv", "tsv", "psv"] {
        let explicit = dir.path().join(format!("explicit.{to}.lzma"));
        let explicit_run = run_on_two(&["convert", "--to", to, "-o"], &explicit, &source);
        assert!(
            explicit_run.status.success(),
            "{to} -o *.lzma: {}",
            stderr_of(&explicit_run)
        );
        assert_values(&explicit, json!([["1", "Amina"]]));

        let flagged_base = dir.path().join(format!("flagged.{to}"));
        let flagged_run = run_on_two(
            &["convert", "--to", to, "--output-compression", "lzma", "-o"],
            &flagged_base,
            &source,
        );
        assert!(
            flagged_run.status.success(),
            "{to} --output-compression lzma: {}",
            stderr_of(&flagged_run)
        );
        assert_values(
            &dir.path().join(format!("flagged.{to}.lzma")),
            json!([["1", "Amina"]]),
        );
    }

    assert!(no_staging_file_remains(dir.path()));
}

fn build_two_sheet_workbook(dir: &Path) -> PathBuf {
    let path = dir.join("book.xlsx");
    let mut workbook = Workbook::new();

    let people = workbook.add_worksheet().set_name("people").unwrap();
    people.write_string(0, 0, "id").unwrap();
    people.write_string(0, 1, "name").unwrap();
    people.write_number(1, 0, 1.0).unwrap();
    people.write_string(1, 1, "Amina").unwrap();

    let notes = workbook.add_worksheet().set_name("notes").unwrap();
    notes.write_string(0, 0, "note").unwrap();
    notes.write_string(1, 0, "hello").unwrap();

    workbook.save(&path).unwrap();
    path
}

#[test]
fn sheet_and_table_fanout_compression_reopens_each_value() {
    let dir = tempfile::tempdir().expect("tempdir");
    let book = build_two_sheet_workbook(dir.path());
    let sheets_dir = dir.path().join("sheets");
    let sheet_run = run_on(
        &[
            "convert",
            "--sheet",
            "all",
            "--to",
            "jsonl",
            "--output-dir",
            sheets_dir.to_str().unwrap(),
            "--output-compression",
            "zstd",
        ],
        &book,
    );
    assert!(
        sheet_run.status.success(),
        "sheets: {}",
        stderr_of(&sheet_run)
    );
    assert_values(
        &sheets_dir.join("book-people.jsonl.zst"),
        json!([["1", "Amina"]]),
    );
    assert_values(&sheets_dir.join("book-notes.jsonl.zst"), json!([["hello"]]));

    let database = dir.path().join("shop.sqlite");
    let connection = Connection::open(&database).expect("create database");
    connection
        .execute_batch(
            "CREATE TABLE users (id INTEGER, name TEXT);
             INSERT INTO users VALUES (1, 'Amina');
             CREATE TABLE orders (id INTEGER, total REAL);
             INSERT INTO orders VALUES (10, 9.99);",
        )
        .expect("populate database");
    connection.close().expect("close database");

    let tables_dir = dir.path().join("tables");
    let table_run = run_on(
        &[
            "convert",
            "--table",
            "all",
            "--to",
            "jsonl",
            "--output-dir",
            tables_dir.to_str().unwrap(),
            "--output-compression",
            "bzip2",
        ],
        &database,
    );
    assert!(
        table_run.status.success(),
        "tables: {}",
        stderr_of(&table_run)
    );
    assert_values(
        &tables_dir.join("shop-users.jsonl.bz2"),
        json!([["1", "Amina"]]),
    );
    assert_values(
        &tables_dir.join("shop-orders.jsonl.bz2"),
        json!([["10", "9.99"]]),
    );
}

#[test]
fn final_compressed_names_drive_collision_and_skip_existing_checks() {
    let dir = tempfile::tempdir().expect("tempdir");
    let json_input = write_file(dir.path(), "same.json", "[{\"value\":1}]\n");
    let tsv_input = write_file(dir.path(), "same.tsv", "value\n2\n");
    let collision_dir = dir.path().join("collision");
    let collision = iqleb()
        .args([
            "convert",
            "--to",
            "csv",
            "--output-dir",
            collision_dir.to_str().unwrap(),
            "--output-compression",
            "gzip",
        ])
        .args([&json_input, &tsv_input])
        .output()
        .expect("run colliding compressed batch");
    assert!(!collision.status.success());
    assert!(stderr_of(&collision).contains("would both write"));
    assert!(!collision_dir.join("same.csv.gz").exists());

    let source = write_file(dir.path(), "source.csv", CSV);
    let output_dir = dir.path().join("skip");
    std::fs::create_dir_all(&output_dir).unwrap();
    let existing = output_dir.join("source.jsonl.gz");
    std::fs::write(&existing, b"keep this compressed destination").unwrap();
    let skipped = run_on(
        &[
            "convert",
            "--to",
            "jsonl",
            "--output-dir",
            output_dir.to_str().unwrap(),
            "--output-compression",
            "gzip",
            "--skip-existing",
        ],
        &source,
    );
    assert!(skipped.status.success(), "{}", stderr_of(&skipped));
    assert_eq!(
        std::fs::read(&existing).unwrap(),
        b"keep this compressed destination"
    );
    assert!(!output_dir.join("source.jsonl").exists());
}

#[test]
fn explicit_paths_match_or_receive_the_selected_suffix() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = write_file(dir.path(), "source.csv", CSV);

    let plain_base = dir.path().join("plain.jsonl");
    let plain = run_on_two(
        &[
            "convert",
            "--to",
            "jsonl",
            "--output-compression",
            "gzip",
            "-o",
        ],
        &plain_base,
        &source,
    );
    assert!(plain.status.success(), "{}", stderr_of(&plain));
    assert!(dir.path().join("plain.jsonl.gz").is_file());
    assert!(!plain_base.exists());

    let matching = dir.path().join("matching.jsonl.gz");
    let same = run_on_two(
        &[
            "convert",
            "--to",
            "jsonl",
            "--output-compression",
            "gzip",
            "-o",
        ],
        &matching,
        &source,
    );
    assert!(same.status.success(), "{}", stderr_of(&same));
    assert!(matching.is_file());
    assert!(!dir.path().join("matching.jsonl.gz.gz").exists());

    let mismatch = dir.path().join("mismatch.jsonl.gz");
    let rejected = run_on_two(
        &[
            "convert",
            "--to",
            "jsonl",
            "--output-compression",
            "zstd",
            "-o",
        ],
        &mismatch,
        &source,
    );
    assert!(!rejected.status.success());
    assert!(stderr_of(&rejected).contains("conflicts"));
    assert!(!mismatch.exists());
}

#[test]
fn unsupported_targets_and_stdout_reject_compression_selection() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = write_file(dir.path(), "source.csv", CSV);

    let binary = run_on(
        &["convert", "--to", "parquet", "--output-compression", "gzip"],
        &source,
    );
    assert!(!binary.status.success());
    assert!(stderr_of(&binary).contains("only applies to tabular text outputs"));
    assert!(!dir.path().join("source.parquet.gz").exists());

    let stdout = run_on(
        &[
            "convert",
            "--to",
            "jsonl",
            "--output-compression",
            "gzip",
            "-o",
            "-",
        ],
        &source,
    );
    assert!(!stdout.status.success());
    assert!(stderr_of(&stdout).contains("stdout"));
}

#[test]
fn document_target_refusals_name_tabular_outputs_and_suggest_no_unreachable_target() {
    let dir = tempfile::tempdir().expect("tempdir");
    let notes = write_file(dir.path(), "notes.md", "# Title\n\nBody\n");

    let flag = run_on(
        &[
            "convert",
            "--to",
            "plain-text",
            "--output-compression",
            "gzip",
        ],
        &notes,
    );
    assert!(!flag.status.success());
    assert_eq!(
        stderr_of(&flag).trim(),
        "--output-compression gzip only applies to tabular text outputs (CSV, TSV, PSV, delimited text, JSON, JSONL), not PLAIN-TEXT."
    );

    let suffix = run_on_two(
        &["convert", "--to", "plain-text", "-o"],
        dir.path().join("notes.txt.gz"),
        &notes,
    );
    assert!(!suffix.status.success());
    let message = stderr_of(&suffix);
    assert!(message.contains("tabular text outputs"), "{message}");
    assert!(!message.contains("Choose CSV"), "{message}");
}

#[test]
fn txt_gz_destination_writes_gzip_delimited_text() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = write_file(dir.path(), "seed.csv", CSV);

    let inferred = dir.path().join("inferred.txt.gz");
    let explicit = dir.path().join("explicit.txt.gz");
    for (args, output) in [
        (vec!["convert", "-o"], &inferred),
        (vec!["convert", "--to", "delimited-text", "-o"], &explicit),
    ] {
        let run = iqleb()
            .args(args)
            .arg(output)
            .arg(&source)
            .output()
            .expect("run compressed delimited-text conversion");
        assert!(run.status.success(), "{}", stderr_of(&run));
        assert_eq!(
            std::fs::read(output).unwrap()[..2],
            [0x1f, 0x8b],
            "{}",
            output.display()
        );
        assert_eq!(inspect_json(output)["rowCount"], 2);
    }

    assert!(no_staging_file_remains(dir.path()));
}
