use crate::common::{
    core_fixture, listing as written, run_args as run, run_with_stdin, stderr_of, write_file,
};
use std::path::{Path, PathBuf};
use std::process::Output;

const PEOPLE: &str = "id,name\n1,a\n2,b\n";

const OPTIONS: [(&str, &[&str]); 7] = [
    ("--all-strings", &[]),
    ("--delimiter", &[";"]),
    ("--quote", &["'"]),
    ("--escape", &["\\"]),
    ("--comment", &["#"]),
    ("--no-header", &[]),
    ("--input-encoding", &["utf-8"]),
];

fn with_option(base: &[&str], option: (&str, &[&str])) -> Vec<String> {
    base.iter()
        .map(|arg| arg.to_string())
        .chain([option.0.to_string()])
        .chain(option.1.iter().map(|arg| arg.to_string()))
        .collect()
}

fn run_with(base: &[&str], option: (&str, &[&str])) -> Output {
    let args = with_option(base, option);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    run(&args)
}

fn convert_to(dir: &Path, source: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    let output = run(&[
        "convert",
        source.to_str().unwrap(),
        "--to",
        path.extension().unwrap().to_str().unwrap(),
        "-o",
        path.to_str().unwrap(),
    ]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    path
}

fn sqlite(dir: &Path) -> PathBuf {
    let path = dir.join("data.sqlite");
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch("create table t(id integer); insert into t values (1);")
        .unwrap();
    path
}

fn non_delimited(dir: &Path) -> Vec<(PathBuf, &'static str)> {
    let csv = write_file(dir, "people.csv", PEOPLE);
    vec![
        (convert_to(dir, &csv, "data.parquet"), "Parquet"),
        (convert_to(dir, &csv, "data.arrow"), "Arrow IPC (Feather)"),
        (convert_to(dir, &csv, "data.json"), "JSON"),
        (convert_to(dir, &csv, "data.jsonl"), "JSONL"),
        (convert_to(dir, &csv, "data.xlsx"), "Excel (xlsx)"),
        (sqlite(dir), "SQLite"),
        (core_fixture("people.ods"), "OpenDocument Spreadsheet"),
        (core_fixture("orc-decimals/prices.orc"), "ORC"),
        (
            core_fixture("docx/lo-strong-emphasis.docx"),
            "DOCX document",
        ),
        (
            write_file(dir, "prose.txt", "hello world\nsecond line.\n"),
            "plain text document",
        ),
    ]
}

fn refusal(input: &Path, kind: &str, flag: &str) -> String {
    let applies_to = if kind == "plain text document" {
        "delimited text (CSV, TSV, PSV and TXT tables) inputs, not to a TXT read as a plain text document"
    } else {
        "delimited text (CSV, TSV, PSV and TXT) inputs"
    };
    format!(
        "'{}' is {kind} — {flag} only applies to {applies_to}.",
        input.display()
    )
}

fn target(input: &Path) -> &'static str {
    match input.extension().and_then(|extension| extension.to_str()) {
        Some("docx") | Some("txt") => "markdown",
        Some("jsonl") => "csv",
        _ => "jsonl",
    }
}

#[test]
fn every_delimited_option_is_refused_on_every_non_delimited_input() {
    let dir = tempfile::tempdir().unwrap();
    for (input, kind) in non_delimited(dir.path()) {
        for option in OPTIONS {
            let read_as_delimited = kind == "plain text document"
                && ["--delimiter", "--input-encoding"].contains(&option.0);
            if read_as_delimited {
                continue;
            }
            let out = dir.path().join("out");
            std::fs::create_dir_all(&out).unwrap();
            let output = run_with(
                &[
                    "convert",
                    input.to_str().unwrap(),
                    "--to",
                    target(&input),
                    "--output-dir",
                    out.to_str().unwrap(),
                ],
                option,
            );
            assert_eq!(output.status.code(), Some(1), "{input:?} {}", option.0);
            assert!(
                stderr_of(&output).contains(&refusal(&input, kind, option.0)),
                "{input:?} {}: {}",
                option.0,
                stderr_of(&output)
            );
            assert!(written(&out).is_empty(), "{input:?} {}", option.0);
        }
    }
}

#[test]
fn standard_output_and_file_routes_refuse_before_writing() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "people.csv", PEOPLE);
    let parquet = convert_to(dir.path(), &csv, "data.parquet");
    let target_file = dir.path().join("out.jsonl");
    for option in OPTIONS {
        let piped = run_with(
            &[
                "convert",
                parquet.to_str().unwrap(),
                "--to",
                "jsonl",
                "-o",
                "-",
            ],
            option,
        );
        assert_eq!(piped.status.code(), Some(1), "{}", option.0);
        assert!(piped.stdout.is_empty(), "{}", option.0);
        assert!(
            stderr_of(&piped).contains(&refusal(&parquet, "Parquet", option.0)),
            "{}",
            stderr_of(&piped)
        );
        let file = run_with(
            &[
                "convert",
                parquet.to_str().unwrap(),
                "-o",
                target_file.to_str().unwrap(),
            ],
            option,
        );
        assert_eq!(file.status.code(), Some(1), "{}", option.0);
        assert!(!target_file.exists(), "{}", option.0);
    }
}

#[test]
fn dry_run_json_and_inspect_agree_with_convert() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "people.csv", PEOPLE);
    let parquet = convert_to(dir.path(), &csv, "data.parquet");
    for option in OPTIONS {
        let message = refusal(&parquet, "Parquet", option.0);

        let dry = run_with(
            &[
                "convert",
                parquet.to_str().unwrap(),
                "--to",
                "jsonl",
                "--dry-run",
            ],
            option,
        );
        assert_eq!(dry.status.code(), Some(1), "{}", option.0);
        assert!(
            String::from_utf8_lossy(&dry.stdout).contains(&format!("refused: {message}")),
            "{}",
            String::from_utf8_lossy(&dry.stdout)
        );

        let json = run_with(
            &[
                "convert",
                parquet.to_str().unwrap(),
                "--to",
                "jsonl",
                "--json",
            ],
            option,
        );
        assert_eq!(json.status.code(), Some(1), "{}", option.0);
        let report: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
        assert_eq!(report["failed"], 1);
        assert_eq!(report["results"][0]["status"], "failed");
        assert_eq!(report["results"][0]["error"], message.as_str());

        let inspected = run_with(&["inspect", parquet.to_str().unwrap()], option);
        assert_eq!(inspected.status.code(), Some(1), "{}", option.0);
        assert!(stderr_of(&inspected).contains(&message), "{}", option.0);
    }
    assert!(!dir.path().join("data.jsonl").exists());
}

#[test]
fn delimited_text_inputs_still_accept_the_options() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["people.csv", "people.tsv", "people.psv", "people.txt"] {
        let input = write_file(dir.path(), name, "id,name\n1,a\n2,b\n3,c\n4,d\n");
        for option in OPTIONS {
            let output = run_with(
                &[
                    "convert",
                    input.to_str().unwrap(),
                    "--to",
                    "jsonl",
                    "-o",
                    "-",
                ],
                option,
            );
            assert!(
                !stderr_of(&output).contains("only applies to delimited text"),
                "{name} {}: {}",
                option.0,
                stderr_of(&output)
            );
        }
    }
}

#[test]
fn a_delimited_txt_file_keeps_accepting_delimiter_and_encoding() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "table.txt", "id;name\n1;a\n2;b\n");
    let output = run(&[
        "convert",
        input.to_str().unwrap(),
        "--to",
        "jsonl",
        "-o",
        "-",
        "--delimiter",
        ";",
    ]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "{\"id\":1,\"name\":\"a\"}\n{\"id\":2,\"name\":\"b\"}\n"
    );
}

#[test]
fn a_batch_refuses_only_the_non_delimited_input() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "people.csv", PEOPLE);
    let parquet = convert_to(dir.path(), &csv, "data.parquet");
    for option in OPTIONS {
        let out = dir.path().join("out");
        let _ = std::fs::remove_dir_all(&out);
        let output = run_with(
            &[
                "convert",
                csv.to_str().unwrap(),
                parquet.to_str().unwrap(),
                "--to",
                "jsonl",
                "--output-dir",
                out.to_str().unwrap(),
                "--json",
            ],
            option,
        );
        assert_eq!(output.status.code(), Some(1), "{}", option.0);
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["converted"], 1, "{}", option.0);
        assert_eq!(report["failed"], 1, "{}", option.0);
        assert_eq!(report["results"][1]["status"], "failed", "{}", option.0);
        assert_eq!(
            report["results"][1]["error"],
            refusal(&parquet, "Parquet", option.0).as_str()
        );
        assert_eq!(written(&out), ["people.jsonl"], "{}", option.0);
    }
}

#[test]
fn standard_input_with_from_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.csv");
    for option in OPTIONS {
        let args = with_option(
            &[
                "convert",
                "-",
                "--from",
                "json",
                "-o",
                out.to_str().unwrap(),
            ],
            option,
        );
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let output = run_with_stdin(&args, "[{\"id\":1}]");
        assert_eq!(output.status.code(), Some(1), "{}", option.0);
        assert!(
            stderr_of(&output).contains(&format!(
                "is JSON — {} only applies to delimited text",
                option.0
            )),
            "{}: {}",
            option.0,
            stderr_of(&output)
        );
        assert!(!out.exists(), "{}", option.0);
    }
}

fn utf16le(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

#[test]
fn input_encoding_still_reads_a_txt_as_a_plain_text_document() {
    let dir = tempfile::tempdir().unwrap();
    let latin1 = write_file(dir.path(), "latin1.txt", b"caf\xe9 au lait\nsecond line\n");
    let utf16 = write_file(
        dir.path(),
        "utf16.txt",
        utf16le("hello world\nsecond line.\n"),
    );
    let table = write_file(dir.path(), "table.txt", "id,name\n1,a\n2,b\n");
    for (input, encoding) in [
        (&latin1, "windows-1252"),
        (&utf16, "utf-16le"),
        (&table, "utf-8"),
    ] {
        for to in ["markdown", "docx"] {
            let out = dir.path().join(format!("out.{to}"));
            let output = run(&[
                "convert",
                input.to_str().unwrap(),
                "--to",
                to,
                "-o",
                out.to_str().unwrap(),
                "--input-encoding",
                encoding,
            ]);
            assert!(
                output.status.success(),
                "{input:?} {to}: {}",
                stderr_of(&output)
            );
            assert!(out.exists(), "{input:?} {to}");
            std::fs::remove_file(&out).unwrap();
        }
        let inspected = run(&[
            "inspect",
            input.to_str().unwrap(),
            "--input-encoding",
            encoding,
        ]);
        assert!(
            inspected.status.success(),
            "{input:?}: {}",
            stderr_of(&inspected)
        );
    }
}

#[test]
fn a_plain_text_document_refuses_the_other_options_with_a_true_sentence() {
    let dir = tempfile::tempdir().unwrap();
    let prose = write_file(dir.path(), "prose.txt", "hello world\nsecond line.\n");
    let output = run(&[
        "convert",
        prose.to_str().unwrap(),
        "--to",
        "markdown",
        "-o",
        "-",
        "--quote",
        "'",
        "--input-encoding",
        "utf-8",
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr_of(&output).contains(&refusal(&prose, "plain text document", "--quote")),
        "{}",
        stderr_of(&output)
    );
}

#[test]
fn several_options_are_named_in_one_sentence() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "people.csv", PEOPLE);
    let parquet = convert_to(dir.path(), &csv, "data.parquet");
    let path = parquet.display();
    for (flags, named) in [
        (
            &["--all-strings", "--delimiter", ";"][..],
            "--all-strings and --delimiter only apply",
        ),
        (
            &["--all-strings", "--no-header", "--comment", "#"][..],
            "--all-strings, --comment and --no-header only apply",
        ),
        (
            &["--all-strings", "--column-type", "id=text"][..],
            "--column-type and --schema-file and --all-strings only apply",
        ),
    ] {
        let mut args = vec!["convert", parquet.to_str().unwrap(), "--to", "jsonl"];
        args.extend_from_slice(flags);
        let output = run(&args);
        assert_eq!(output.status.code(), Some(1));
        assert!(
            stderr_of(&output).contains(&format!(
                "'{path}' is Parquet — {named} to delimited text (CSV, TSV, PSV and TXT) inputs."
            )),
            "{}",
            stderr_of(&output)
        );
    }
}
