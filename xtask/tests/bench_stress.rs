use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use serde_json::{json, Value};

use crate::common::{path_str, read_json, stderr};

const FAKE: &str = r##"
use std::path::Path;
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let program = std::env::current_exe().unwrap();
    let name = program.file_stem().unwrap().to_str().unwrap();
    if name == "systemd-run" {
        if args.contains(&"-c".to_owned()) {
            println!("{}", 512 << 20);
            return;
        }
        let at = args.iter().position(|arg| arg == "--").unwrap() + 1;
        let mut inner = std::process::Command::new(&args[at]);
        let ended = inner.args(&args[at + 1..]).env("UNDER_CAP", "1").status().unwrap();
        std::process::exit(ended.code().unwrap());
    }
    if args[0] == "--version" {
        println!("iqleb 1.0");
        return;
    }
    assert!(!args.contains(&"-j".to_owned()) && std::env::var("IQLEB_CPU_BUDGET").is_err());
    let out = args.iter().position(|arg| arg == "-o").map(|at| &args[at + 1]).unwrap();
    std::fs::write(out, "PAR1 cut off").unwrap();
    let hidden = Path::new(out).with_file_name(".out.parquet.1.iqleb-tmp");
    let spill = std::env::temp_dir().join("spill");
    let budget = std::env::var("IQLEB_MEMORY_BUDGET_MB").unwrap();
    let capped = std::env::var("UNDER_CAP").is_ok();
    match (name, budget.as_str()) {
        ("iqleb", "512") => {
            std::fs::write(spill, "").unwrap();
            std::fs::write(hidden, "half").unwrap();
            std::thread::sleep(std::time::Duration::from_secs(60));
        }
        ("early", "256") if capped => std::process::exit(3),
        ("careless", "256") if capped => std::process::exit(137),
        ("careless", "256") if out.ends_with(".parquet") => {
            std::hint::black_box(vec![1u8; 300 << 20]);
        }
        ("careless", "256") if out.ends_with(".jsonl") => std::process::exit(3),
        ("careless", "256") => std::fs::write(hidden, "half").unwrap(),
        ("careless", "255") => refuse(256),
        ("careless", "127") => {
            std::fs::rename(out, spill).unwrap();
            refuse(128);
        }
        _ => {}
    }
}
fn refuse(required: u64) {
    println!(r#"{{"results":[{{"errorKind":"needs-memory","errorFields":{{"requiredMib":"{required}"}}}}]}}"#);
    std::process::exit(1);
}
"##;

fn stress(tools: &Path, args: &[&str]) -> Output {
    let path = std::env::var_os("PATH").unwrap();
    let path = std::iter::once(tools.to_owned()).chain(std::env::split_paths(&path));
    let mut command = Command::new(env!("CARGO_BIN_EXE_xtask"));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
        .args(["bench", "stress"])
        .args(args)
        .env("PATH", std::env::join_paths(path).unwrap())
        .env("IQLEB_CPU_BUDGET", "1")
        .env(crate::common::SHARED_BUILD, "1")
        .stdin(Stdio::null())
        .output()
        .expect("run xtask")
}

fn entry<'a>(document: &'a Value, id: &str) -> &'a Value {
    let mut entries = document["stress"].as_array().unwrap().iter();
    entries.find(|entry| entry["id"] == id).unwrap()
}

fn under_the_cap(document: &Value) -> Value {
    let mut entries = document["stress"].as_array().unwrap().iter();
    let capped = |entry: &&Value| entry["tool"] == "iqleb" && entry["cgroup_limit_mb"] == 512;
    let entry = entries.find(capped).unwrap();
    json!([entry["status"], entry["budget_mb"]])
}

#[test]
fn a_smoke_run_stays_within_every_budget_and_refuses_below_the_floor() {
    let dir = tempfile::tempdir().unwrap();
    let json = dir.path().join("stress.json");
    let output = stress(
        dir.path(),
        &[
            "--ulimit-probe",
            "--bin",
            path_str(&crate::common::built_iqleb()),
            "--corpus-dir",
            path_str(&dir.path().join("corpus")),
            "--output",
            path_str(&json),
        ],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let document = read_json(&json);
    let entries = document["stress"].as_array().unwrap();
    let count = |wanted: &dyn Fn(&Value) -> bool| entries.iter().filter(|it| wanted(it)).count();
    assert_eq!(count(&|it| it["cgroup_limit_mb"] == 512), 2);
    let converted = |it: &Value| {
        it["status"] == "ok"
            && it["exit_code"] == 0
            && it["cgroup_limit_mb"].is_null()
            && it["ulimit_as_mb"].is_null()
    };
    assert_eq!(count(&converted), 7 * 2, "{entries:#?}");
    for entry in entries {
        assert_eq!(entry["leftover_temp_files"], json!([]), "{entry}");
        if entry["tool"] == "iqleb" && entry["status"] == "ok" && entry["exit_code"] == 0 {
            let ceiling = entry["budget_mb"].as_u64().unwrap() << 20;
            assert!(
                entry["peak_rss_bytes"].as_u64().unwrap() <= ceiling,
                "{entry}"
            );
            assert!(entry["sustained_mib_s"].as_f64().unwrap() > 0.0, "{entry}");
            assert_eq!(entry["validation"]["passed"], true, "{entry}");
        }
    }
    let refused: Vec<Value> = entries
        .iter()
        .filter(|entry| entry["id"] == "stress_budget_floor_refusal")
        .map(|entry| json!([entry["budget_mb"], entry["exit_code"], entry["status"]]))
        .collect();
    assert_eq!(refused, [json!([255, 1, "ok"]), json!([127, 1, "ok"])]);
    let probe = entry(&document, "stress_ulimit_probe");
    if cfg!(target_os = "linux") {
        assert_eq!(probe["status"], "ok", "{probe}");
        assert!(probe["overhead_bytes"].as_u64().unwrap() > 0, "{probe}");
        let failed_first = probe["notes"].as_str().unwrap().contains("it: 256 MiB ");
        assert_eq!(failed_first, probe["ulimit_as_mb"] != 256, "{probe}");
    } else {
        assert_eq!(probe["status"], "skip", "{probe}");
    }
    let caveats = document["caveats"].to_string();
    assert!(caveats.contains("smaller than the 2 GB"), "{caveats}");
    assert_eq!(
        document["tools"]["duckdb"]["skip_reason"],
        "not used by bench stress"
    );
}

#[test]
fn a_missing_refusal_a_corrupt_output_and_a_file_left_by_a_cancel_fail_the_run() {
    let document = fake_run("iqleb", &["--ulimit-probe"]);
    let corrupt = entry(&document, "stress_csv_to_parquet");
    assert_eq!(corrupt["status"], "validation_failed", "{corrupt}");
    let accepted = entry(&document, "stress_budget_floor_refusal");
    assert_eq!(accepted["status"], "failed", "{accepted}");
    let cancelled = entry(&document, "stress_sigint_cancel");
    assert_eq!(cancelled["status"], "failed", "{cancelled}");
    assert!(cancelled["cancel_latency_ms"].as_f64().unwrap() < 30_000.0);
    assert!(details(cancelled).contains("ms after the signal"));
    assert_eq!(cancelled["peak_temp_disk_bytes"], 4, "{cancelled}");
    assert_eq!(
        cancelled["leftover_temp_files"],
        json!([".out.parquet.1.iqleb-tmp", "out.parquet", "spill"])
    );
    if cfg!(target_os = "linux") {
        let probe = entry(&document, "stress_ulimit_probe");
        assert_eq!(probe["status"], "failed", "{probe}");
        let notes = probe["notes"].as_str().unwrap();
        assert!(notes.contains("converts: 256 MiB exit 0, 384"), "{notes}");
        assert_eq!(under_the_cap(&document), json!(["validation_failed", 256]));
    }
}

#[test]
fn a_high_peak_an_error_exit_and_files_left_by_a_finished_run_fail_it() {
    let document = fake_run("careless", &[]);
    for (id, runs, reason) in [
        ("stress_csv_to_parquet", 1, "is above 256 MiB"),
        ("stress_parquet_to_jsonl", 1, "exit 3 without a message"),
        ("stress_parquet_to_csv", 1, "left behind: .out.parquet.1"),
        ("stress_budget_floor_refusal", 2, "the refusal left 1 files"),
    ] {
        let mut failed = document["stress"].as_array().unwrap().clone();
        failed.retain(|entry| entry["id"] == id && entry["status"] == "failed");
        failed.retain(|entry| details(entry).contains(reason));
        assert_eq!(failed.len(), runs, "{id}: {document:#}");
    }
    if cfg!(target_os = "linux") {
        assert_eq!(under_the_cap(&document), json!(["oom", 256]));
    }
}

#[test]
fn an_early_end_with_a_corrupt_output_is_not_a_skipped_cancel() {
    let document = fake_run("early", &[]);
    let cancelled = entry(&document, "stress_sigint_cancel");
    assert_eq!(cancelled["status"], "validation_failed", "{cancelled}");
    if cfg!(target_os = "linux") {
        assert_eq!(under_the_cap(&document), json!(["failed", 256]));
    }
}

fn details(entry: &Value) -> &str {
    entry["validation"]["details"].as_str().unwrap()
}

fn fake_run(name: &str, flags: &[&str]) -> Value {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("fake.rs");
    fs::write(&source, FAKE).unwrap();
    let fake = dir
        .path()
        .join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    let built = Command::new("rustc")
        .arg(&source)
        .arg("-o")
        .arg(&fake)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", stderr(&built));
    crate::common::write_executable(&dir.path().join("systemd-run"), fs::read(&fake).unwrap());
    let json = dir.path().join("stress.json");
    let corpus = dir.path().join("corpus");
    let mut args = vec!["--budgets", "256", "--bin", path_str(&fake)];
    args.extend([
        "--corpus-dir",
        path_str(&corpus),
        "--output",
        path_str(&json),
    ]);
    args.extend(flags);
    let output = stress(dir.path(), &args);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert!(stderr(&output).contains("stress runs failed"));
    read_json(&json)
}
