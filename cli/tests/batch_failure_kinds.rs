use crate::common::{convert_in as run, run_with_stdin, stderr_of, stdout_of, write_file};
use rust_xlsxwriter::Workbook;
use serde_json::Value;
use std::path::Path;

fn entries(output: &std::process::Output) -> Vec<Value> {
    let document: Value = serde_json::from_str(&stdout_of(output)).expect("json document");
    document["results"].as_array().expect("results").clone()
}

fn entry_for<'a>(entries: &'a [Value], input: &str) -> &'a Value {
    entries
        .iter()
        .find(|entry| entry["input"] == input)
        .unwrap_or_else(|| panic!("no entry for {input}"))
}

fn png(dir: &Path) {
    image::RgbImage::new(3, 3).save(dir.join("i.png")).unwrap();
}

fn workbook(dir: &Path, file: &str, sheets: usize) {
    let mut book = Workbook::new();
    for index in 0..sheets {
        let sheet = book
            .add_worksheet()
            .set_name(format!("Sheet_number_{index:05}"))
            .unwrap();
        sheet.write_string(0, 0, "a").unwrap();
    }
    book.save(dir.join(file)).unwrap();
}

#[test]
fn a_batch_unsupported_conversion_carries_the_single_input_kind_and_fields() {
    let dir = tempfile::tempdir().unwrap();
    png(dir.path());
    write_file(dir.path(), "a.csv", "x,y\n1,2\n");
    let single = run(dir.path(), &["i.png", "--to", "parquet", "--json"]);
    let expected = entries(&single).remove(0);
    let batch = run(
        dir.path(),
        &[
            "a.csv",
            "i.png",
            "--to",
            "parquet",
            "--output-dir",
            "out",
            "--json",
        ],
    );
    let all = entries(&batch);
    let failed = entry_for(&all, "i.png");
    assert_eq!(failed["errorKind"], "unsupported-conversion");
    assert_eq!(failed["errorFields"], expected["errorFields"]);
    assert_eq!(
        failed["error"],
        format!("i.png: {}", expected["error"].as_str().unwrap())
    );
    assert!(failed.get("output").is_none());
}

#[test]
fn a_batch_unsupported_conversion_line_names_its_input() {
    let dir = tempfile::tempdir().unwrap();
    png(dir.path());
    write_file(dir.path(), "a.csv", "x,y\n1,2\n");
    write_file(dir.path(), "b.csv", "x,y\n3,4\n");
    let mixed = run(
        dir.path(),
        &[
            "a.csv",
            "i.png",
            "b.csv",
            "--to",
            "parquet",
            "--output-dir",
            "out",
        ],
    );
    assert!(stderr_of(&mixed).contains("i.png: Converting PNG to PARQUET isn't supported"));
    let twin = run(
        dir.path(),
        &["a.csv", "b.csv", "--to", "csv", "--output-dir", "out"],
    );
    let text = stderr_of(&twin);
    assert!(text.contains("a.csv: Converting CSV to CSV isn't supported"));
    assert!(text.contains("b.csv: Converting CSV to CSV isn't supported"));
    assert!(text.ends_with("2 of 2 conversions failed.\n"));
}

#[test]
fn a_dry_run_names_an_unsupported_conversion_once() {
    let dir = tempfile::tempdir().unwrap();
    png(dir.path());
    write_file(dir.path(), "a.csv", "x,y\n1,2\n");
    let args = [
        "a.csv",
        "i.png",
        "--to",
        "parquet",
        "--output-dir",
        "out",
        "--dry-run",
    ];
    let text = run(dir.path(), &args);
    assert!(
        stdout_of(&text).contains("\ni.png: refused: Converting PNG to PARQUET isn't supported")
    );
}

#[test]
fn other_batch_failures_keep_their_own_wording() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", "x,y\n1,2\n");
    let output = run(
        dir.path(),
        &[
            "a.csv",
            "missing.csv",
            "--to",
            "parquet",
            "--output-dir",
            "out",
        ],
    );
    assert!(stderr_of(&output).starts_with("Could not read 'missing.csv': "));
    let json = run(
        dir.path(),
        &[
            "a.csv",
            "missing.csv",
            "--to",
            "parquet",
            "--output-dir",
            "out",
            "--json",
        ],
    );
    let all = entries(&json);
    let failed = entry_for(&all, "missing.csv");
    assert!(failed["error"]
        .as_str()
        .unwrap()
        .starts_with("Could not read"));
    write_file(dir.path(), "rand.xlsx", "hello world");
    let fanned = run(dir.path(), &["rand.xlsx", "--sheet", "all", "--to", "csv"]);
    assert!(stderr_of(&fanned).starts_with("'rand.xlsx' isn't valid"));
}

#[test]
fn a_fanout_unsupported_conversion_carries_kind_fields_and_name() {
    let dir = tempfile::tempdir().unwrap();
    png(dir.path());
    write_file(dir.path(), "a.csv", "x,y\n1,2\n");
    let output = run(
        dir.path(),
        &[
            "i.png",
            "a.csv",
            "--page",
            "all",
            "--to",
            "csv",
            "--output-dir",
            "out",
            "--json",
        ],
    );
    let all = entries(&output);
    let failed = entry_for(&all, "i.png");
    assert_eq!(failed["errorKind"], "unsupported-conversion");
    assert_eq!(failed["errorFields"]["from"], "PNG");
    assert!(failed["error"].as_str().unwrap().starts_with("i.png: "));
}

fn first_entry(dir: &Path, args: &[&str]) -> Value {
    let flags = ["--output-dir", "out", "--overwrite", "--json"];
    entries(&run(dir, &[args, &flags].concat())).remove(0)
}

#[test]
fn a_fanout_that_cannot_list_its_input_keeps_the_plain_run_kind_and_fields() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "rand.xlsx", "hello world");
    write_file(dir.path(), "cut.xlsx", b"PK\x03\x04abc");
    write_file(dir.path(), "notdb.db", vec![b'x'; 200]);
    write_file(dir.path(), "bad.png", b"\x89PNG\r\n\x1a\nxxxx");
    write_file(dir.path(), "liar.jpg", {
        let mut bytes = Vec::new();
        image::RgbImage::new(3, 3)
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .unwrap();
        bytes
    });
    let cases = [
        ("missing.xlsx", "--sheet", "csv"),
        ("rand.xlsx", "--sheet", "csv"),
        ("cut.xlsx", "--sheet", "csv"),
        ("notdb.db", "--table", "csv"),
        ("bad.png", "--page", "bmp"),
        ("liar.jpg", "--page", "png"),
    ];
    for (input, flag, to) in cases {
        let plain = first_entry(dir.path(), &[input, "--to", to]);
        let fanned = first_entry(dir.path(), &[input, flag, "all", "--to", to]);
        assert!(plain["errorKind"].is_string(), "{input}");
        assert_eq!(plain["errorKind"], fanned["errorKind"], "{input}");
        assert_eq!(plain["errorFields"], fanned["errorFields"], "{input}");
    }
}

#[test]
fn a_dry_run_fanout_refusal_keeps_the_listing_error_text() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "rand.xlsx", "hello world");
    let output = run(
        dir.path(),
        &[
            "rand.xlsx",
            "--sheet",
            "all",
            "--to",
            "csv",
            "--dry-run",
            "--json",
        ],
    );
    let text = stdout_of(&output);
    assert!(text.contains("isn't valid"), "{text}");
}

#[test]
fn an_outside_source_root_refusal_echoes_the_root_as_typed() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src/2025")).unwrap();
    std::fs::create_dir_all(dir.path().join("other")).unwrap();
    write_file(dir.path(), "other/x.csv", "a\n1\n");
    write_file(dir.path(), "src/2025/r.csv", "a\n1\n");
    for root in ["src", "./src/"] {
        let text = run(
            dir.path(),
            &["other/x.csv", "--output-dir", "o", "--source-root", root],
        );
        assert_eq!(
            stderr_of(&text),
            format!(
                "'other/x.csv' is outside --source-root '{root}'; convert each root in its own run.\n1 of 1 conversions failed.\n"
            )
        );
        let json = run(
            dir.path(),
            &[
                "other/x.csv",
                "--output-dir",
                "o",
                "--source-root",
                root,
                "--json",
            ],
        );
        let all = entries(&json);
        let message = all[0]["error"].as_str().unwrap();
        assert!(
            message.contains(&format!("--source-root '{root}'")),
            "{message}"
        );
    }
    let accepted = run(
        dir.path(),
        &[
            "src/2025/r.csv",
            "--output-dir",
            "o",
            "--source-root",
            "src",
        ],
    );
    assert_eq!(accepted.status.code(), Some(0));
    assert!(dir.path().join("o/2025/r.parquet").exists());
}

#[test]
fn the_stdin_fanout_refusal_lists_at_most_three_sheet_names() {
    let dir = tempfile::tempdir().unwrap();
    workbook(dir.path(), "many.xlsx", 3000);
    workbook(dir.path(), "three.xlsx", 3);
    let args = [
        "convert", "-", "--from", "xlsx", "--to", "csv", "-o", "-", "--sheet", "ALL",
    ];
    let many = run_with_stdin(&args, std::fs::read(dir.path().join("many.xlsx")).unwrap());
    let message = stderr_of(&many);
    assert!(message.len() < 1024, "{}", message.len());
    assert!(message.contains(
        "the names are: Sheet_number_00000, Sheet_number_00001, Sheet_number_00002 and 2997 more."
    ));
    let three = run_with_stdin(&args, std::fs::read(dir.path().join("three.xlsx")).unwrap());
    assert!(stderr_of(&three)
        .contains("the names are: Sheet_number_00000, Sheet_number_00001, Sheet_number_00002."));
}
