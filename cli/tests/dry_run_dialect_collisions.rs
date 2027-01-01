use crate::common::{iqleb, stderr_of, stdout_of, write_file};
use serde_json::Value;
use std::path::Path;
use std::process::Output;

const CASES: [(&str, &str, &[&str]); 11] = [
    (
        "t.csv",
        "The delimiter and quote characters (--delimiter and --quote on the command line) must differ (both ',').",
        &["--delimiter", ",", "--quote", ","],
    ),
    (
        "t.csv",
        "The delimiter and escape characters (--delimiter and --escape on the command line) must differ (both ',').",
        &["--delimiter", ",", "--escape", ","],
    ),
    (
        "t.csv",
        "The delimiter and comment characters (--delimiter and --comment on the command line) must differ (both ';').",
        &["--delimiter", ";", "--comment", ";"],
    ),
    (
        "t.csv",
        "The quote and escape characters (--quote and --escape on the command line) must differ (both '\"').",
        &["--quote", "\"", "--escape", "\""],
    ),
    (
        "t.csv",
        "The quote and comment characters (--quote and --comment on the command line) must differ (both ''').",
        &["--quote", "'", "--comment", "'"],
    ),
    (
        "t.csv",
        "The escape and comment characters (--escape and --comment on the command line) must differ (both '#').",
        &["--escape", "#", "--comment", "#"],
    ),
    (
        "t.csv",
        "The delimiter and quote characters (--delimiter and --quote on the command line) must differ (both ',').",
        &["--quote", ","],
    ),
    (
        "t.tsv",
        "The delimiter and comment characters (--delimiter and --comment on the command line) must differ (both '\\t').",
        &["--comment", "\\t"],
    ),
    (
        "t.psv",
        "The delimiter and escape characters (--delimiter and --escape on the command line) must differ (both '|').",
        &["--escape", "|"],
    ),
    (
        "t.txt",
        "The delimiter and quote characters (--delimiter and --quote on the command line) must differ (both ';').",
        &["--delimiter", ";", "--quote", ";"],
    ),
    (
        "sep.csv",
        "The delimiter and quote characters (--delimiter and --quote on the command line) must differ (both ';').",
        &["--quote", ";"],
    ),
];

fn fixture(dir: &Path) {
    write_file(dir, "t.csv", "a,b\n1,2\n");
    write_file(dir, "t.tsv", "a\tb\n1\t2\n");
    write_file(dir, "t.psv", "a|b\n1|2\n");
    write_file(dir, "t.txt", "a,b\n1,2\n");
    write_file(dir, "sep.csv", "sep=;\na;b\n1;2\n");
}

fn run(dir: &Path, input: &str, options: &[&str], extra: &[&str]) -> Output {
    iqleb()
        .current_dir(dir)
        .args(["convert", input])
        .args(options)
        .args(["-o", "out.json"])
        .args(extra)
        .output()
        .unwrap()
}

#[test]
fn dry_run_refuses_a_marker_collision_with_the_real_runs_message() {
    for (input, message, options) in CASES {
        let dir = tempfile::tempdir().unwrap();
        fixture(dir.path());
        let real = run(dir.path(), input, options, &[]);
        assert_eq!(real.status.code(), Some(1), "{input} {options:?}");
        assert_eq!(stderr_of(&real).trim(), message, "{input} {options:?}");

        let dry = run(dir.path(), input, options, &["--dry-run"]);
        let (stdout, stderr) = (stdout_of(&dry), stderr_of(&dry));
        assert_eq!(dry.status.code(), Some(1), "{input} {options:?}: {stdout}");
        assert!(stdout.contains(message), "{input} {options:?}: {stdout}");
        assert!(!stdout.contains("(would convert)"), "{stdout}");
        assert!(
            stderr.contains("1 of 1 conversions would be refused."),
            "{stderr}"
        );
        assert!(!dir.path().join("out.json").exists());
    }
}

#[test]
fn dry_run_json_reports_a_marker_collision_as_refused() {
    for (input, message, options) in CASES {
        let dir = tempfile::tempdir().unwrap();
        fixture(dir.path());
        let dry = run(dir.path(), input, options, &["--dry-run", "--json"]);
        let plan: Value = serde_json::from_slice(&dry.stdout).unwrap();
        assert_eq!(dry.status.code(), Some(1), "{input} {options:?}");
        assert_eq!(plan["refused"], 1, "{input} {options:?}");
        assert_eq!(plan["would_convert"], 0, "{input} {options:?}");
        assert_eq!(plan["results"][0]["status"], "refused");
        assert_eq!(plan["results"][0]["error"], message, "{input} {options:?}");
    }
}

#[test]
fn dry_run_still_plans_a_dialect_without_collisions() {
    let dir = tempfile::tempdir().unwrap();
    fixture(dir.path());
    let dry = run(
        dir.path(),
        "t.csv",
        &[
            "--delimiter",
            ";",
            "--quote",
            "'",
            "--escape",
            "\\",
            "--comment",
            "#",
        ],
        &["--dry-run"],
    );
    assert_eq!(dry.status.code(), Some(0), "{}", stderr_of(&dry));
    assert!(stdout_of(&dry).contains("would convert"));
}

#[test]
fn dry_run_refuses_an_input_encoding_that_cannot_decode_the_start_of_the_file() {
    let dir = tempfile::tempdir().unwrap();
    fixture(dir.path());
    let options = ["--input-encoding", "utf-16le"];
    let real = run(dir.path(), "t.csv", &options, &[]);
    let dry = run(dir.path(), "t.csv", &options, &["--dry-run", "--json"]);
    let plan: Value = serde_json::from_slice(&dry.stdout).unwrap();
    assert_eq!(real.status.code(), Some(1));
    assert_eq!(dry.status.code(), Some(1));
    assert_eq!(plan["results"][0]["error"], stderr_of(&real).trim());
}
