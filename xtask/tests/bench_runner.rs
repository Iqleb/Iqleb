use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use serde_json::Value;

use crate::common::{path_str, read_json, stderr};

const FAKE: &str = r#"
use std::io::Write;
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let exe = std::env::current_exe().unwrap();
    let name = exe.file_stem().unwrap().to_string_lossy().into_owned();
    if args[0] == "--version" {
        println!("{name} 1.0");
        return;
    }
    let mut log = std::fs::OpenOptions::new().append(true).create(true)
        .open(std::env::var("FAKE_LOG").unwrap()).unwrap();
    writeln!(log, "{name}").unwrap();
    if std::env::vars().any(|(key, _)| key == "IQLEB_CPU_BUDGET" || key == "OMP_NUM_THREADS") {
        eprintln!("a thread control was inherited");
        std::process::exit(4);
    }
    if name == "duckdb" {
        eprintln!("this tool is broken");
        std::process::exit(3);
    }
    let rows = std::env::var("FAKE_ROWS").unwrap();
    match args.iter().position(|arg| arg == "-o").map(|at| &args[at + 1]) {
        Some(out) if out.ends_with(".jsonl") => { std::fs::copy(rows, out).unwrap(); }
        Some(out) => std::fs::write(out, "PAR1 cut off").unwrap(),
        None if name == "mlr" => std::io::stdout().write_all(&std::fs::read(rows).unwrap()).unwrap(),
        None => {}
    }
}
"#;

fn bench(args: &[&str], envs: &[(&str, &Path)]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("bench")
        .args(args)
        .env(crate::common::SHARED_BUILD, "1")
        .envs(envs.iter().copied())
        .stdin(Stdio::null())
        .output()
        .expect("run xtask")
}

#[test]
fn a_smoke_run_measures_checks_and_renders_every_workload() {
    let dir = tempfile::tempdir().unwrap();
    let (json, md) = (dir.path().join("result.json"), dir.path().join("result.md"));
    let iqleb = crate::common::built_iqleb();
    let output = bench(
        &[
            "run",
            "--threads",
            "single",
            "--iterations",
            "2",
            "--warmup",
            "0",
            "--tools",
            "iqleb",
            "--bin",
            path_str(&iqleb),
            "--corpus-dir",
            path_str(&dir.path().join("corpus")),
            "--output",
            path_str(&json),
            "--markdown",
            path_str(&md),
        ],
        &[],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let document = read_json(&json);
    let own: Vec<&Value> = document["workloads"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["tool"] == "iqleb")
        .collect();
    assert_eq!(own.len(), 17);
    for entry in own {
        let id = entry["id"].as_str().unwrap();
        if id.starts_with("avro") || id.starts_with("orc") {
            assert_eq!(entry["status"], "skip", "{id}");
            assert!(entry["notes"]
                .as_str()
                .unwrap()
                .starts_with("SKIP: fixture"));
            continue;
        }
        assert_eq!(entry["status"], "ok", "{entry}");
        assert_eq!(entry["samples"].as_array().unwrap().len(), 2, "{id}");
        assert!(entry["summary"]["peak_rss_max_bytes"].as_u64().unwrap() > 1 << 20);
        assert!(entry["summary"]["output_bytes"].as_u64().unwrap() > 0);
        assert!(entry["summary"]["median_wall_ms"].as_f64().unwrap() > 0.0);
    }
    assert_eq!(
        document["tools"]["duckdb"]["skip_reason"],
        "excluded by --tools"
    );

    let rendered = bench(&["render", "--input", path_str(&json)], &[]);
    assert!(rendered.status.success(), "{}", stderr(&rendered));
    assert_eq!(rendered.stdout, fs::read(&md).unwrap());
}

#[test]
fn rounds_interleave_and_a_broken_or_corrupt_result_fails_the_run() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("fake.rs");
    fs::write(&source, FAKE).unwrap();
    let suffix = std::env::consts::EXE_SUFFIX;
    let tools = dir.path().join("tools");
    fs::create_dir(&tools).unwrap();
    let program = |name: &str| tools.join(format!("{name}{suffix}"));
    let built = Command::new("rustc")
        .arg(&source)
        .arg("-o")
        .arg(program("iqleb"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", stderr(&built));
    let fake = fs::read(program("iqleb")).unwrap();
    for name in ["duckdb", "qsv", "mlr"] {
        crate::common::write_executable(&program(name), &fake);
    }
    let path = std::env::var_os("PATH").unwrap();
    let path =
        std::env::join_paths(std::iter::once(tools.clone()).chain(std::env::split_paths(&path)))
            .unwrap();
    let corpus = dir.path().join("corpus");
    let (json, log) = (dir.path().join("result.json"), dir.path().join("log.txt"));
    let output = bench(
        &[
            "run",
            "--threads",
            "default",
            "--iterations",
            "2",
            "--tools",
            "duckdb,qsv,miller",
            "--bin",
            path_str(&program("iqleb")),
            "--corpus-dir",
            path_str(&corpus),
            "--output",
            path_str(&json),
        ],
        &[
            ("PATH", Path::new(&path)),
            ("FAKE_LOG", &log),
            ("IQLEB_CPU_BUDGET", Path::new("1")),
            ("OMP_NUM_THREADS", Path::new("1")),
            ("FAKE_ROWS", &corpus.join("smoke/tabular/mixed.jsonl")),
        ],
    );
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert!(stderr(&output).contains("measurements failed"));
    let document = read_json(&json);
    let entry = |id: &str, tool: &str| {
        document["workloads"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["id"] == id && entry["tool"] == tool)
            .unwrap()
    };
    let corrupt = entry("csv_to_parquet_snappy", "iqleb");
    assert_eq!(corrupt["status"], "validation_failed");
    assert_eq!(corrupt["validation"]["passed"], false);
    assert_eq!(corrupt["samples"][0]["exit_code"], 0);
    let broken = entry("csv_to_jsonl", "duckdb");
    assert_eq!(broken["status"], "failed");
    assert_eq!(broken["samples"][0]["exit_code"], 3);
    assert!(broken["summary"].is_null() && corrupt["summary"].is_null());
    assert_eq!(broken["validation"]["details"], "this tool is broken");
    for tool in ["iqleb", "qsv", "miller"] {
        let valid = entry("csv_to_jsonl", tool);
        assert_eq!(valid["status"], "ok", "{valid}");
        assert_eq!(valid["samples"].as_array().unwrap().len(), 2);
    }
    let log = fs::read_to_string(&log).unwrap();
    let round = ["iqleb", "qsv", "mlr"];
    let expected: Vec<&str> = ["iqleb", "duckdb", "qsv", "mlr"]
        .into_iter()
        .chain(round)
        .chain(round)
        .collect();
    let order: Vec<&str> = log.lines().collect();
    assert!(
        order.windows(expected.len()).any(|part| part == expected),
        "{log}"
    );
}

#[test]
fn a_usage_error_exits_two_and_an_unreadable_result_one() {
    assert_eq!(
        bench(&["run", "--tier", "huge"], &[]).status.code(),
        Some(2)
    );
    assert_eq!(bench(&["render"], &[]).status.code(), Some(2));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("result.json");
    fs::write(&path, "{\"schema_version\":\"benchmark-results.v9\"}").unwrap();
    let output = bench(&["render", "--input", path_str(&path)], &[]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("schema_version"));
}
