use crate::common;

use common::{iqleb, stderr_of, stdout_of, write_file};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Output;
use std::time::SystemTime;

const CSV: &str = "a,b\n1,2\n3,4\n";

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("in/sub")).unwrap();
    std::fs::create_dir_all(root.join("out")).unwrap();
    std::fs::create_dir_all(root.join("cased")).unwrap();
    write_file(root, "in/a.csv", CSV);
    write_file(root, "in/b.tsv", "a\tb\n1\t2\n");
    write_file(root, "in/sub/c.csv", CSV);
    write_file(root, "in/x.csv", CSV);
    write_file(root, "in/x.tsv", "a\tb\n1\t2\n");
    write_file(root, "in/notes.xyz", "?");
    write_file(root, "in/doc.md", "# title\n");
    write_file(
        root,
        "in/note.txt",
        "A first paragraph of prose.\n\nA second paragraph.\n",
    );
    write_file(root, "cased/Z.bin", "z");
    write_file(root, "cased/z.bin", "z");
    write_file(root, "in/Case.csv", CSV);
    write_file(root, "in/case.csv", CSV);
    let made = iqleb()
        .current_dir(root)
        .env("IQLEB_MEMORY_BUDGET_MB", "2048")
        .args(["convert", "in/a.csv", "-o", "in/a.parquet"])
        .output()
        .unwrap();
    assert!(made.status.success(), "{}", stderr_of(&made));
    write_file(root, "out/b.parquet", "occupied");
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

fn json(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {}", stdout_of(output)))
}

fn native(path: &str) -> String {
    path.replace('/', std::path::MAIN_SEPARATOR_STR)
}

fn listing(dir: &Path) -> BTreeMap<String, (u64, SystemTime)> {
    let mut entries = BTreeMap::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(folder) = pending.pop() {
        let metadata = std::fs::metadata(&folder).unwrap();
        entries.insert(
            folder
                .strip_prefix(dir)
                .unwrap()
                .to_string_lossy()
                .into_owned(),
            (0, metadata.modified().unwrap()),
        );
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let metadata = std::fs::metadata(&path).unwrap();
                entries.insert(
                    path.strip_prefix(dir)
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                    (metadata.len(), metadata.modified().unwrap()),
                );
            }
        }
    }
    entries
}

fn status_pair(plan: &str) -> &'static str {
    match plan {
        "would_convert" => "converted",
        "would_skip" => "skipped",
        _ => "failed",
    }
}

fn assert_agrees_with_real_run(args: &[&str]) {
    let planned = fixture();
    let real = fixture();
    let dry = run(planned.path(), &[args, &["--dry-run", "--json"]].concat());
    let actual = run(real.path(), &[args, &["--json"]].concat());
    assert_eq!(dry.status.code(), actual.status.code(), "{args:?}");
    assert!(listing(planned.path()).keys().eq(fixture_listing().keys()));
    if actual.stdout.is_empty() {
        let plan = json(&dry);
        for result in plan["results"].as_array().unwrap() {
            assert_eq!(result["status"], "refused", "{args:?}: {plan}");
        }
        return;
    }
    let plan = json(&dry);
    let done = json(&actual);
    let planned_results = plan["results"].as_array().unwrap();
    let real_results = done["results"].as_array().unwrap();
    assert_eq!(planned_results.len(), real_results.len(), "{args:?}");
    for (planned, real) in planned_results.iter().zip(real_results) {
        assert_eq!(planned["input"], real["input"], "{args:?}");
        assert_eq!(
            status_pair(planned["status"].as_str().unwrap()),
            real["status"].as_str().unwrap(),
            "{args:?}: {planned} vs {real}"
        );
        if !real["output"].is_null() {
            assert_eq!(planned["output"], real["output"], "{args:?}");
        }
        if real["status"] == "failed" {
            let prefix = format!("{}: ", real["input"].as_str().unwrap());
            let error = real["error"].as_str().unwrap();
            assert_eq!(
                planned["error"],
                error.strip_prefix(&prefix).unwrap_or(error),
                "{args:?}"
            );
        }
    }
}

fn fixture_listing() -> BTreeMap<String, (u64, SystemTime)> {
    listing(fixture().path())
}

#[test]
fn names_equal_a_real_run_over_mixed_batches() {
    for args in [
        &["in/a.csv", "in/b.tsv", "in/sub/c.csv"][..],
        &["in/a.csv", "in/b.tsv", "in/sub/c.csv", "--to", "jsonl"],
        &[
            "in/a.csv",
            "in/b.tsv",
            "in/sub/c.csv",
            "--output-dir",
            "out",
        ],
        &[
            "in/a.csv",
            "in/b.tsv",
            "in/sub/c.csv",
            "--output-dir",
            "fresh/deeper",
        ],
        &[
            "in/a.csv",
            "in/b.tsv",
            "in/sub/c.csv",
            "--output-dir",
            "out",
            "--source-root",
            "in",
        ],
        &[
            "in/a.csv",
            "in/b.tsv",
            "--output-dir",
            "out",
            "--skip-existing",
        ],
        &["in/a.csv", "in/b.tsv", "--output-dir", "out", "--overwrite"],
        &[
            "in/a.csv",
            "in/b.tsv",
            "--output-compression",
            "gzip",
            "--to",
            "csv",
        ],
        &["in/a.csv", "in/notes.xyz", "in/sub", "in/b.tsv"],
        &["in/a.csv", "in/b.tsv", "--to", "docx"],
        &["in/a.csv", "in/b.tsv", "--sheet", "Sheet1"],
        &["in/a.csv", "in/a.parquet"],
        &["in/x.csv", "in/x.tsv", "--output-dir", "out"],
        &["in/a.csv", "in/missing.csv"],
        &["in/a.csv", "in/a.csv", "in/b.tsv", "--output-dir", "out"],
        &["in/*.csv"],
        &["in/note.txt", "in/doc.md", "in/a.csv", "--to", "docx"],
        &[
            "in/note.txt",
            "in/doc.md",
            "--to",
            "md",
            "--output-dir",
            "out",
        ],
        &["in/Case.csv", "in/case.csv"],
        &["in/Case.csv", "in/case.csv", "--output-dir", "out"],
        &["in/Case.csv", "in/case.csv", "--output-dir", "fresh"],
        &["in/Case.csv", "in/case.csv", "--output-dir", "cased"],
    ] {
        assert_agrees_with_real_run(args);
    }
}

#[test]
fn single_file_plans_agree_with_a_real_run() {
    for args in [
        &["in/a.csv"][..],
        &["in/a.csv", "-o", "out/renamed.parquet"],
        &["in/a.csv", "-o", "out/b.jsonl", "--skip-existing"],
        &["in/a.csv", "--to", "docx"],
        &["in/a.csv", "-o", "in/a.csv"],
        &["in/a.parquet", "--to", "parquet"],
        &["in/a.parquet", "-o", "in/a.parquet"],
        &["in/doc.md", "--verify"],
        &[
            "in/a.csv",
            "--to",
            "tsv",
            "-o",
            "out/res.tsv",
            "--output-compression",
            "gzip",
        ],
        &[
            "in/a.csv",
            "--to",
            "tsv",
            "-o",
            "out/res.tsv",
            "--output-compression",
            "zstd",
        ],
        &["in/note.txt", "--to", "docx"],
        &["in/note.txt", "--to", "md"],
        &["in/note.txt", "-o", "out/note.docx"],
        &["in/a.csv", "--verify"],
        &["in/a.csv", "--output-dir", "out", "--to", "csv"],
        &["in/sub/c.csv", "--output-dir", "out", "--source-root", "in"],
    ] {
        assert_agrees_with_real_run(args);
    }
}

#[test]
fn skip_existing_marks_present_outputs() {
    let dir = fixture();
    let output = run(
        dir.path(),
        &[
            "in/a.csv",
            "in/b.tsv",
            "--output-dir",
            "out",
            "--skip-existing",
            "--dry-run",
        ],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr_of(&output));
    let text = stdout_of(&output);
    assert!(
        text.contains(&format!(
            "in/b.tsv → {} (would skip: already exists)",
            native("out/b.parquet")
        )),
        "{text}"
    );
    assert!(
        text.contains(&format!(
            "in/a.csv → {} (would convert)",
            native("out/a.parquet")
        )),
        "{text}"
    );
    assert!(
        text.contains("1 would convert, 1 would skip, 0 refused"),
        "{text}"
    );
}

#[test]
fn invalid_target_is_explained() {
    let dir = fixture();
    let output = run(
        dir.path(),
        &["in/a.csv", "in/b.tsv", "--to", "docx", "--dry-run"],
    );
    assert_eq!(output.status.code(), Some(1));
    let text = stdout_of(&output);
    assert!(text.contains("in/a.csv: refused:"), "{text}");
    assert!(text.contains("isn't supported"), "{text}");
    assert!(text.contains("2 refused"), "{text}");
}

#[test]
fn json_document_has_a_stable_shape() {
    let dir = fixture();
    let output = run(
        dir.path(),
        &[
            "in/a.csv",
            "in/b.tsv",
            "in/notes.xyz",
            "--output-dir",
            "out",
            "--skip-existing",
            "--dry-run",
            "--json",
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    let plan = json(&output);
    let mut keys: Vec<_> = plan.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "plan",
            "refused",
            "results",
            "total",
            "would_convert",
            "would_skip"
        ]
    );
    assert_eq!(plan["plan"], 1);
    assert_eq!(plan["total"], 3);
    assert_eq!(plan["would_convert"], 1);
    assert_eq!(plan["would_skip"], 1);
    assert_eq!(plan["refused"], 1);
    let results = plan["results"].as_array().unwrap();
    assert_eq!(
        results[0],
        serde_json::json!({"input": "in/a.csv", "output": native("out/a.parquet"), "to": "parquet", "status": "would_convert"})
    );
    assert_eq!(
        results[1],
        serde_json::json!({"input": "in/b.tsv", "output": native("out/b.parquet"), "to": "parquet", "status": "would_skip", "reason": "already exists"})
    );
    assert_eq!(results[2]["input"], "in/notes.xyz");
    assert_eq!(results[2]["status"], "refused");
    assert!(results[2]["error"].as_str().unwrap().contains("notes.xyz"));
    assert!(results[2].get("output").is_none());
}

#[test]
fn nothing_is_written_anywhere() {
    for args in [
        &["in/a.csv", "in/b.tsv", "--output-dir", "out"][..],
        &["in/a.csv", "in/b.tsv", "--output-dir", "fresh/deeper"],
        &[
            "in/a.csv",
            "in/b.tsv",
            "in/sub/c.csv",
            "--output-dir",
            "fresh",
            "--source-root",
            "in",
        ],
        &["in/a.csv", "in/b.tsv"],
        &["in/a.csv"],
        &["in/a.csv", "-o", "fresh/one.parquet"],
        &["in/x.csv", "in/x.tsv", "--output-dir", "out"],
    ] {
        for json in [false, true] {
            let dir = fixture();
            let before = listing(dir.path());
            let mut full = args.to_vec();
            full.push("--dry-run");
            if json {
                full.push("--json");
            }
            run(dir.path(), &full);
            assert_eq!(before, listing(dir.path()), "{full:?}");
        }
    }
}

#[test]
fn exit_codes_follow_the_plan() {
    let dir = fixture();
    let clean = run(
        dir.path(),
        &["in/a.csv", "in/b.tsv", "--overwrite", "--dry-run"],
    );
    assert_eq!(clean.status.code(), Some(0), "{}", stderr_of(&clean));
    let refused = run(
        dir.path(),
        &["in/a.csv", "in/notes.xyz", "--overwrite", "--dry-run"],
    );
    assert_eq!(refused.status.code(), Some(1));
    assert!(stdout_of(&refused).contains("1 would convert, 0 would skip, 1 refused"));
}

#[test]
fn unsupported_shapes_are_refused_clearly() {
    let dir = fixture();
    for args in [
        &["-", "--from", "csv", "-o", "out/x.parquet"][..],
        &["in/a.csv", "-o", "-"],
    ] {
        let output = run(dir.path(), &[args, &["--dry-run"]].concat());
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        let message = stderr_of(&output);
        assert!(
            message.contains("--dry-run can't plan stdin or stdout conversions yet"),
            "{args:?}: {message}"
        );
        assert!(output.stdout.is_empty(), "{args:?}");
    }
}

#[test]
fn a_directory_input_is_refused_per_input() {
    let dir = fixture();
    let output = run(
        dir.path(),
        &["in/a.csv", "in/sub", "--overwrite", "--dry-run", "--json"],
    );
    assert_eq!(output.status.code(), Some(1));
    let plan = json(&output);
    assert_eq!(plan["results"][0]["status"], "would_convert");
    assert_eq!(plan["results"][1]["status"], "refused");
    assert!(plan["results"][1]["error"]
        .as_str()
        .unwrap()
        .contains("is a directory"));
}

#[test]
fn a_missing_input_is_unreadable() {
    let dir = fixture();
    let output = run(
        dir.path(),
        &["in/a.csv", "in/missing.csv", "--dry-run", "--json"],
    );
    assert_eq!(output.status.code(), Some(1));
    let plan = json(&output);
    assert_eq!(plan["results"][1]["status"], "refused");
    assert!(plan["results"][1]["error"]
        .as_str()
        .unwrap()
        .contains("missing.csv"));
}

#[test]
fn collisions_refuse_the_batch_like_a_real_run() {
    let dir = fixture();
    let output = run(
        dir.path(),
        &[
            "in/x.csv",
            "in/x.tsv",
            "in/a.csv",
            "--output-dir",
            "out",
            "--dry-run",
            "--json",
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    let plan = json(&output);
    assert_eq!(plan["would_convert"], 0);
    assert_eq!(plan["refused"], 3);
    assert!(plan["results"][0]["error"]
        .as_str()
        .unwrap()
        .contains("would both write"));
}

#[test]
fn overwriting_a_selected_input_is_refused() {
    let dir = fixture();
    let output = run(
        dir.path(),
        &["in/a.csv", "in/a.parquet", "--dry-run", "--json"],
    );
    assert_eq!(output.status.code(), Some(1));
    let plan = json(&output);
    assert_eq!(plan["would_convert"], 0);
    assert!(plan["results"][0]["error"]
        .as_str()
        .unwrap()
        .contains("would overwrite selected input"));
}

#[test]
fn default_run_is_unchanged_without_the_flag() {
    let dir = fixture();
    let output = run(dir.path(), &["in/a.csv", "in/b.tsv", "--overwrite"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr_of(&output));
    assert!(dir.path().join("in/b.parquet").exists());
    assert!(stdout_of(&output).contains("2 files converted"));
}

#[test]
fn output_flag_refusals_match_a_real_run() {
    for args in [
        &["in/a.csv", "in/b.tsv", "-o", "out/x.parquet"][..],
        &["in/a.csv", "-o", "out/"],
        &[
            "in/a.csv",
            "-o",
            "out/x.csv.gz",
            "--output-compression",
            "zstd",
        ],
        &["in/a.csv", "--output-compression", "gzip"],
    ] {
        let planned = fixture();
        let real = fixture();
        let dry = run(planned.path(), &[args, &["--dry-run"]].concat());
        let actual = run(real.path(), args);
        assert_eq!(dry.status.code(), actual.status.code(), "{args:?}");
        if actual.status.code() == Some(1) && actual.stdout.is_empty() {
            assert!(
                (stdout_of(&dry) + &stderr_of(&dry)).contains(stderr_of(&actual).trim_end()),
                "{args:?}: {} vs {}",
                stdout_of(&dry) + &stderr_of(&dry),
                stderr_of(&actual)
            );
        }
    }
}

#[test]
fn human_text_names_refusals_with_their_output() {
    let dir = fixture();
    let output = run(
        dir.path(),
        &["in/x.csv", "in/x.tsv", "--output-dir", "out", "--dry-run"],
    );
    assert_eq!(output.status.code(), Some(1));
    let text = stdout_of(&output);
    assert!(
        text.contains(&format!(
            "in/x.csv → {}: refused: ",
            native("out/x.parquet")
        )),
        "{text}"
    );
    assert!(
        text.contains("0 would convert, 0 would skip, 2 refused"),
        "{text}"
    );
}

#[test]
fn an_input_outside_the_source_root_is_refused() {
    let dir = fixture();
    let output = run(
        dir.path(),
        &[
            "in/a.csv",
            "--output-dir",
            "out",
            "--source-root",
            "in/sub",
            "--dry-run",
            "--json",
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    let error = json(&output)["results"][0]["error"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(error.contains("is outside --source-root"), "{error}");
}
