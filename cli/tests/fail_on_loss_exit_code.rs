use std::path::Path;
use std::process::Output;

use crate::common::{iqleb, outputs_named, run_with_stdin, stderr_of, write_file};

const LOSSY: &str = "id\n0.1234567890123456789\n";
const CLEAN: &str = "id\n1\n";
const DAMAGED: &str = "{\"id\":1}\n{\"id\":\n";

fn convert(dir: &Path, args: &[&str]) -> Output {
    iqleb()
        .current_dir(dir)
        .args(["convert", "--fail-on-loss"])
        .args(args)
        .output()
        .unwrap()
}

fn assert_code(output: &Output, code: i32) {
    assert_eq!(output.status.code(), Some(code), "{}", stderr_of(output));
}

fn database(dir: &Path, name: &str, tables: &str) {
    let connection = rusqlite::Connection::open(dir.join(name)).unwrap();
    connection.execute_batch(tables).unwrap();
}

#[test]
fn one_refused_file_exits_three_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "ids.csv", LOSSY);
    for json in [&[][..], &["--json"]] {
        let args = [&["ids.csv", "--to", "xlsx"][..], json].concat();
        assert_code(&convert(dir.path(), &args), 3);
        assert!(outputs_named(dir.path(), "xlsx").is_empty());
    }
}

#[test]
fn a_refused_file_from_standard_input_exits_three() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("ids.xlsx");
    let args = ["convert", "-", "--from", "csv", "--fail-on-loss", "-o"];
    let args = [&args[..], &[out.to_str().unwrap()]].concat();
    assert_code(&run_with_stdin(&args, LOSSY), 3);
    assert!(!out.exists());
}

#[test]
fn a_refused_combination_exits_three() {
    let dir = tempfile::tempdir().unwrap();
    super::fail_on_loss::tagged_png(dir.path());
    let output = convert(dir.path(), &["shot.png", "--combine", "-o", "album.pdf"]);
    assert_code(&output, 3);
    assert!(!dir.path().join("album.pdf").exists());
}

#[test]
fn a_batch_exits_three_only_when_every_failure_is_a_refusal() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "ids.csv", LOSSY);
    write_file(dir.path(), "more.csv", LOSSY);
    write_file(dir.path(), "clean.csv", CLEAN);
    write_file(dir.path(), "bad.jsonl", DAMAGED);
    for json in [&[][..], &["--json"]] {
        for (inputs, code) in [
            (&["ids.csv", "clean.csv"][..], 3),
            (&["ids.csv", "more.csv"], 3),
            (&["ids.csv", "clean.csv", "--skip-existing"], 3),
            (&["ids.csv", "bad.jsonl"], 1),
            (&["bad.jsonl", "ids.csv", "clean.csv"], 1),
            (&["ids.csv", "missing.csv"], 1),
            (&["bad.jsonl", "clean.csv"], 1),
        ] {
            let replace: &[&str] = match inputs.last() {
                Some(&"--skip-existing") => &[],
                _ => &["--overwrite"],
            };
            let args = [inputs, replace, &["--to", "xlsx"], json].concat();
            assert_code(&convert(dir.path(), &args), code);
        }
    }
    assert_eq!(outputs_named(dir.path(), "xlsx"), ["clean.xlsx"]);
}

#[test]
fn a_fan_out_exits_three_only_when_every_failure_is_a_refusal() {
    let dir = tempfile::tempdir().unwrap();
    let tables = "CREATE TABLE big (v REAL); INSERT INTO big VALUES (9e999);
        CREATE TABLE small (id INTEGER); INSERT INTO small VALUES (1);";
    database(dir.path(), "two.sqlite", tables);
    write_file(dir.path(), "bad.sqlite", "not a database");
    let all = ["--table", "all", "--to", "xlsx", "--overwrite"];
    let refused = convert(dir.path(), &[&["two.sqlite"][..], &all].concat());
    assert_code(&refused, 3);
    let mixed = convert(
        dir.path(),
        &[&["two.sqlite", "bad.sqlite"][..], &all].concat(),
    );
    assert_code(&mixed, 1);
}

#[test]
fn slides_removed_after_a_refused_one_do_not_change_the_code() {
    let dir = tempfile::tempdir().unwrap();
    let deck = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../core/tests/fixtures/pptx/keynote-shaped.pptx");
    std::fs::copy(deck, dir.path().join("deck.pptx")).unwrap();
    let output = convert(dir.path(), &["deck.pptx", "--to", "png", "--page", "all"]);
    assert!(stderr_of(&output).contains("Removed 1 slide image"));
    assert_code(&output, 3);
}

#[test]
fn a_failure_that_is_no_refusal_keeps_its_code() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "ids.csv", LOSSY);
    write_file(dir.path(), "bad.jsonl", DAMAGED);
    write_file(dir.path(), "page.md", "# Title\n");
    for (args, code) in [
        (&["bad.jsonl", "--to", "csv"][..], 1),
        (&["ids.csv", "--to", "csv", "-o", "-"], 1),
        (&["page.md", "--to", "html"], 1),
        (&["ids.csv", "--to", "xlsx", "--jobs", "0"], 2),
        (&["ids.csv", "--to", "xlsx", "--dry-run"], 0),
    ] {
        assert_code(&convert(dir.path(), args), code);
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_refusal_whose_report_was_lost_exits_one() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "ids.csv", LOSSY);
    let full = std::fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .unwrap();
    let output = iqleb()
        .current_dir(dir.path())
        .args(["convert", "ids.csv", "--to", "xlsx", "--fail-on-loss"])
        .arg("--json")
        .stdout(full)
        .output()
        .unwrap();
    assert_code(&output, 1);
}

#[test]
fn converting_every_table_is_not_refused() {
    let dir = tempfile::tempdir().unwrap();
    database(
        dir.path(),
        "shop.db",
        "CREATE TABLE a (id INTEGER); CREATE TABLE b (id INTEGER);",
    );
    assert_code(&convert(dir.path(), &["shop.db", "--to", "csv"]), 3);
    let all = ["shop.db", "--to", "csv", "--table", "all"];
    assert_code(&convert(dir.path(), &all), 0);
    assert_eq!(outputs_named(dir.path(), "csv").len(), 2);
}
