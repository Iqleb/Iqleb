use crate::common::{iqleb, stderr_of, write_file};
use serde_json::Value;
use std::path::Path;
use std::process::Output;

const CSV: &str = "a,b\n1,2\n";
const PROSE: &str = "Hello world.\n\nSecond paragraph.\n";

fn long_name() -> String {
    format!("{}.csv", "l".repeat(250))
}

fn wide_name() -> String {
    format!("{}.csv", "é".repeat(124))
}

fn privileged(dir: &Path) -> bool {
    let probe = dir.join("probe");
    let created = std::fs::File::create(&probe).is_ok();
    let _ = std::fs::remove_file(probe);
    created
}

#[cfg(unix)]
fn make_read_only(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o555)).unwrap();
}

#[cfg(not(unix))]
fn make_read_only(_dir: &Path) {}

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for folder in ["ro", "outdir"] {
        std::fs::create_dir(root.join(folder)).unwrap();
    }
    make_read_only(&root.join("ro"));
    write_file(root, "blocker", "file");
    write_file(root, "a.csv", CSV);
    write_file(root, "b.tsv", "x\ty\n1\t2\n");
    write_file(root, "notes.txt", PROSE);
    write_file(root, "doc.md", "# title\n");
    write_file(root, "occupied.csv", CSV);
    write_file(root, "occupied.parquet", "occupied");
    write_file(root, &long_name(), CSV);
    write_file(root, &wide_name(), CSV);
    dir
}

fn run(dir: &Path, args: &[&str]) -> Output {
    iqleb()
        .current_dir(dir)
        .env("IQLEB_MEMORY_BUDGET_MB", "2048")
        .arg("convert")
        .args(args)
        .output()
        .unwrap()
}

fn results(output: &Output) -> Option<Vec<Value>> {
    let document: Value = serde_json::from_slice(&output.stdout).ok()?;
    Some(document["results"].as_array()?.clone())
}

fn unprefixed(real: &Value) -> Value {
    let prefix = format!("{}: ", real["input"].as_str().unwrap());
    let error = real["error"].as_str().unwrap();
    Value::from(error.strip_prefix(&prefix).unwrap_or(error))
}

fn disagreement(args: &[&str]) -> Option<String> {
    let planned = fixture();
    let real = fixture();
    let dry = run(planned.path(), &[args, &["--dry-run", "--json"]].concat());
    let actual = run(real.path(), &[args, &["--json"]].concat());
    if dry.status.code() != actual.status.code() {
        return Some(format!(
            "exit {:?} vs {:?}: {}",
            dry.status.code(),
            actual.status.code(),
            stderr_of(&actual)
        ));
    }
    let plan = results(&dry)?;
    let message = stderr_of(&actual);
    match results(&actual) {
        None => plan
            .iter()
            .find(|result| {
                result["status"] != "refused"
                    || (!result["output"].is_null()
                        && result["error"].as_str().unwrap_or_default() != message.trim_end())
            })
            .map(|result| format!("plan {result} vs refusal {message}")),
        Some(done) => plan
            .iter()
            .zip(&done)
            .find(|(planned, real)| {
                let pair = match planned["status"].as_str().unwrap() {
                    "would_convert" => "converted",
                    "would_skip" => "skipped",
                    _ => "failed",
                };
                pair != real["status"].as_str().unwrap()
                    || (!planned["output"].is_null()
                        && !real["output"].is_null()
                        && planned["output"] != real["output"])
                    || (real["status"] == "failed" && planned["error"] != unprefixed(real))
            })
            .map(|(planned, real)| format!("plan {planned} vs real {real}")),
    }
}

fn argument_sets() -> Vec<Vec<String>> {
    let long = long_name();
    let wide = wide_name();
    let singles = [
        "a.csv",
        "b.tsv",
        "notes.txt",
        "doc.md",
        "occupied.csv",
        "missing.csv",
        long.as_str(),
        wide.as_str(),
    ];
    let batches: [&[&str]; 6] = [
        &["a.csv", "notes.txt"],
        &["a.csv", "b.tsv"],
        &["a.csv", long.as_str()],
        &["notes.txt", "doc.md"],
        &["a.csv", "occupied.csv", "notes.txt"],
        &["a.csv", "missing.csv"],
    ];
    let flags: [&[&str]; 24] = [
        &[],
        &["--verify"],
        &["--skip-existing"],
        &["--verify", "--skip-existing"],
        &["--to", "jpg"],
        &["--to", "jsonl"],
        &["--to", "pdf"],
        &["--to", "pdf", "--verify"],
        &["--sheet", "3"],
        &["--to", "jpg", "--sheet", "3"],
        &["--verify", "--sheet", "3"],
        &["--output-dir", "ro"],
        &["--output-dir", "outdir"],
        &["--output-dir", "blocker"],
        &["--output-dir", "blocker", "--sheet", "3"],
        &["--output-dir", "blocker", "--to", "jpg"],
        &["--output-dir", "ro", "--verify"],
        &["--output-dir", "ro", "--skip-existing"],
        &["--to", "parquet", "--max-size", "1KB"],
        &["--fail-on-loss"],
        &["--to", "jpg", "--output-dir", "ro"],
        &["--to", "jpg", "--verify"],
        &["--to", "docx", "--verify"],
        &["--to", "docx", "--sheet", "3"],
    ];
    let single_flags: [&[&str]; 9] = [
        &["-o", "outdir/"],
        &["-o", "outdir/", "--to", "jpg"],
        &["-o", "res.parquet"],
        &["-o", "ro/x.parquet"],
        &["-o", "nodir/x.parquet"],
        &["-o", "res.jpg", "--sheet", "3"],
        &["-o", "outdir/", "--sheet", "3"],
        &["-o", "outdir/", "--verify"],
        &["-o", "res.docx", "--verify"],
    ];
    let own = |inputs: &[&str], flags: &[&str]| {
        inputs
            .iter()
            .chain(flags)
            .map(|word| (*word).to_owned())
            .collect::<Vec<_>>()
    };
    let mut sets = Vec::new();
    for flags in flags {
        for input in singles {
            sets.push(own(&[input], flags));
        }
        for inputs in batches {
            sets.push(own(inputs, flags));
        }
    }
    for flags in single_flags {
        for input in singles {
            sets.push(own(&[input], flags));
        }
    }
    sets
}

#[test]
fn plans_agree_with_real_runs_over_the_argument_sets() {
    let sets = argument_sets();
    assert!(sets.len() >= 300, "{}", sets.len());
    let unprivileged = !privileged(&fixture().path().join("ro"));
    let mut disagreements = Vec::new();
    for set in &sets {
        let args: Vec<&str> = set.iter().map(String::as_str).collect();
        let needs_permission_check = args.iter().any(|word| word.starts_with("ro"));
        if needs_permission_check && !unprivileged {
            continue;
        }
        if let Some(found) = disagreement(&args) {
            disagreements.push(format!("{args:?}: {found}"));
        }
    }
    assert!(
        disagreements.is_empty(),
        "{} of {} disagree:\n{}",
        disagreements.len(),
        sets.len(),
        disagreements.join("\n")
    );
}
