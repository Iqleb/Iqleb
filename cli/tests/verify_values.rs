use crate::common;

use common::iqleb;
use serde_json::Value;
use std::path::Path;

const CSV: &str = "id,name,score\n1,Ada,1.5\n2,Grace,\n3,,2.25\n";

fn csv(dir: &Path) -> std::path::PathBuf {
    common::write_file(dir, "data.csv", CSV)
}

fn jsonl(dir: &Path) -> std::path::PathBuf {
    common::write_file(dir, "data.jsonl", "{\"id\":1,\"name\":\"Ada\"}\n")
}

fn run(args: &[&str], input: &Path, output: &Path) -> std::process::Output {
    iqleb()
        .arg("convert")
        .args(args)
        .arg("-o")
        .arg(output)
        .arg(input)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap()
}

fn json(args: &[&str], input: &Path, output: &Path) -> Value {
    let result = run(&[args, &["--json"]].concat(), input, output);
    serde_json::from_slice(&result.stdout).unwrap()
}

#[test]
fn values_verification_reports_its_level_on_parquet_and_arrow() {
    let dir = tempfile::tempdir().unwrap();
    let input = csv(dir.path());
    for name in ["out.parquet", "out.arrow"] {
        let output = dir.path().join(name);
        let result = run(&["--verify=values"], &input, &output);
        assert!(result.status.success(), "{name}");
        let text = String::from_utf8_lossy(&result.stdout);
        assert!(text.contains("✓ verified (values)"), "{text}");
        let summary = json(&["--verify=values", "--overwrite"], &input, &output);
        assert_eq!(summary["results"][0]["verification"], "values", "{name}");
    }
}

#[test]
fn counts_level_is_the_bare_flag_and_reports_counts_in_json_only() {
    let dir = tempfile::tempdir().unwrap();
    let input = csv(dir.path());
    let bare = run(&["--verify"], &input, &dir.path().join("a.parquet"));
    let named = run(&["--verify=counts"], &input, &dir.path().join("b.parquet"));
    assert!(bare.status.success() && named.status.success());
    let bare_text = String::from_utf8_lossy(&bare.stdout).replace("a.parquet", "X");
    let named_text = String::from_utf8_lossy(&named.stdout).replace("b.parquet", "X");
    assert_eq!(bare_text, named_text);
    assert!(bare_text.contains("✓ verified"), "{bare_text}");
    assert!(!bare_text.contains("(counts)"), "{bare_text}");
    let summary = json(&["--verify"], &input, &dir.path().join("c.json"));
    assert_eq!(summary["results"][0]["verification"], "counts");
    let plain = json(&[], &input, &dir.path().join("d.parquet"));
    assert!(plain["results"][0].get("verification").is_none());
}

#[test]
fn values_verification_refuses_every_other_target_before_any_work() {
    let dir = tempfile::tempdir().unwrap();
    let input = jsonl(dir.path());
    for extension in ["csv", "tsv", "psv", "json", "xlsx", "ods"] {
        let output = dir.path().join(format!("out.{extension}"));
        let result = run(&["--verify=values"], &input, &output);
        assert!(!result.status.success(), "{extension}");
        let message = String::from_utf8_lossy(&result.stderr);
        assert!(
            message.contains("--verify=values") && message.contains("Parquet and Arrow IPC"),
            "{extension}: {message}"
        );
        assert!(message.contains("nothing was converted"), "{message}");
        assert!(!output.exists(), "{extension}");
    }
}

#[test]
fn dry_run_reflects_the_values_refusal() {
    let dir = tempfile::tempdir().unwrap();
    let input = jsonl(dir.path());
    let refused = run(
        &["--verify=values", "--dry-run"],
        &input,
        &dir.path().join("out.csv"),
    );
    assert!(!refused.status.success());
    let text = String::from_utf8_lossy(&refused.stdout);
    assert!(text.contains("Parquet and Arrow IPC"), "{text}");
    let allowed = run(
        &["--verify=values", "--dry-run"],
        &input,
        &dir.path().join("out.parquet"),
    );
    assert!(allowed.status.success());
    assert!(!dir.path().join("out.parquet").exists());
}

#[test]
fn an_unknown_verification_level_is_a_usage_error() {
    let dir = tempfile::tempdir().unwrap();
    let input = csv(dir.path());
    let result = run(&["--verify=bytes"], &input, &dir.path().join("o.parquet"));
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("counts"));
}

#[test]
fn values_verification_applies_to_every_conversion_of_a_batch() {
    let dir = tempfile::tempdir().unwrap();
    let first = common::write_file(dir.path(), "a.csv", CSV);
    let second = common::write_file(dir.path(), "b.csv", CSV);
    let out = dir.path().join("out");
    let result = iqleb()
        .args([
            "convert",
            "--verify=values",
            "--to",
            "parquet",
            "--output-dir",
        ])
        .arg(&out)
        .arg(&first)
        .arg(&second)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(result.status.success());
    let text = String::from_utf8_lossy(&result.stdout);
    assert_eq!(text.matches("✓ verified (values)").count(), 2, "{text}");
}

#[test]
fn bare_verify_before_the_input_does_not_swallow_it() {
    let dir = tempfile::tempdir().unwrap();
    let input = csv(dir.path());
    let output = dir.path().join("out.parquet");
    let result = iqleb()
        .args(["convert", "--verify", "--to", "parquet", "-o"])
        .arg(&output)
        .arg(&input)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(result.status.success());
    let positional = iqleb()
        .args(["convert", "--overwrite", "-o"])
        .arg(&output)
        .args(["--verify"])
        .arg(&input)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(positional.status.success());
}

#[test]
fn values_verification_applies_to_a_sheet_fan_out_and_to_stdin() {
    let dir = tempfile::tempdir().unwrap();
    let workbook = Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/people.ods");
    let out = dir.path().join("sheets");
    let fanned = iqleb()
        .args([
            "convert",
            "--verify=values",
            "--to",
            "parquet",
            "--sheet",
            "all",
            "--output-dir",
        ])
        .arg(&out)
        .arg(&workbook)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(fanned.status.success());
    let text = String::from_utf8_lossy(&fanned.stdout);
    assert!(text.contains("✓ verified (values)"), "{text}");
    let target = dir.path().join("piped.parquet");
    let piped = common::run_with_stdin(
        &[
            "convert",
            "--verify=values",
            "--from",
            "csv",
            "-o",
            target.to_str().unwrap(),
            "-",
        ],
        CSV,
    );
    assert!(piped.status.success());
    assert!(String::from_utf8_lossy(&piped.stdout).contains("✓ verified (values)"));
}

#[test]
fn values_verification_cannot_write_to_stdout() {
    let dir = tempfile::tempdir().unwrap();
    let input = jsonl(dir.path());
    let result = iqleb()
        .args(["convert", "--verify=values", "--to", "csv", "-o", "-"])
        .arg(&input)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("--verify"));
}

#[test]
fn every_result_of_a_batch_reports_the_level_that_ran() {
    let dir = tempfile::tempdir().unwrap();
    let first = common::write_file(dir.path(), "a.csv", CSV);
    let second = common::write_file(dir.path(), "b.csv", CSV);
    let out = dir.path().join("out");
    for (flag, level) in [("--verify", "counts"), ("--verify=values", "values")] {
        let result = iqleb()
            .args([
                "convert",
                flag,
                "--json",
                "--overwrite",
                "--to",
                "parquet",
                "--output-dir",
            ])
            .arg(&out)
            .arg(&first)
            .arg(&second)
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        let summary: Value = serde_json::from_slice(&result.stdout).unwrap();
        for entry in summary["results"].as_array().unwrap() {
            assert_eq!(entry["verification"], level);
        }
    }
}

#[test]
fn image_verification_keeps_its_own_levels() {
    let dir = tempfile::tempdir().unwrap();
    let icon = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src-tauri/icons/icon.png");
    let output = dir.path().join("icon.jpg");
    let summary = json(&["--verify", "--to", "jpeg"], &icon, &output);
    assert_eq!(summary["results"][0]["verification"], "structural");
}
