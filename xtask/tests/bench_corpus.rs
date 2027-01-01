use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::Value;

fn generate(corpus: &Path, extra: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["bench", "generate", "--tier", "smoke", "--corpus-dir"])
        .arg(corpus)
        .args(extra)
        .env(crate::common::SHARED_BUILD, "1")
        .stdin(Stdio::null())
        .output()
        .expect("run xtask");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn manifest(corpus: &Path) -> String {
    fs::read_to_string(corpus.join("smoke").join("manifest.json")).unwrap()
}

#[test]
fn two_smoke_corpora_have_identical_sha256_manifests_and_a_match_is_reused() {
    let (first, second) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    generate(first.path(), &[]);
    generate(second.path(), &[]);
    let text = manifest(first.path());
    assert_eq!(text, manifest(second.path()));

    let document: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(document["schema_version"], "bench-corpus-manifest.v1");
    assert_eq!(document["generator_version"], "m6-v1");
    assert_eq!(document["tier"], "smoke");
    assert_eq!(document["seed"], 1_337_000_001_u64);
    let fixtures = document["fixtures"].as_array().unwrap();
    assert_eq!(fixtures.len(), 13);
    for fixture in fixtures {
        let path = first
            .path()
            .join("smoke")
            .join(fixture["relative_path"].as_str().unwrap());
        assert_eq!(
            fs::metadata(&path).unwrap().len(),
            fixture["bytes"].as_u64().unwrap()
        );
        assert_eq!(fixture["sha256"].as_str().unwrap().len(), 64);
        let expected = &fixture["expected"];
        if let Some(schema) = expected["schema"].as_array() {
            assert_eq!(schema.len() as u64, expected["columns"].as_u64().unwrap());
        }
    }

    assert!(generate(first.path(), &[]).starts_with("reused "));
    assert_eq!(manifest(first.path()), text);
}

#[test]
fn a_changed_fixture_is_regenerated() {
    let corpus = tempfile::tempdir().unwrap();
    generate(corpus.path(), &[]);
    let text = manifest(corpus.path());
    let csv = corpus
        .path()
        .join("smoke")
        .join("tabular")
        .join("mixed.csv");
    fs::write(&csv, "id\n1\n").unwrap();
    assert!(generate(corpus.path(), &[]).starts_with("wrote "));
    assert_eq!(manifest(corpus.path()), text);
    assert!(generate(corpus.path(), &["--force"]).starts_with("wrote "));
}

#[test]
fn a_manifest_missing_a_fixture_is_not_reused() {
    let corpus = tempfile::tempdir().unwrap();
    generate(corpus.path(), &[]);
    let text = manifest(corpus.path());
    let mut document: Value = serde_json::from_str(&text).unwrap();
    document["fixtures"].as_array_mut().unwrap().pop();
    let path = corpus.path().join("smoke").join("manifest.json");
    fs::write(&path, document.to_string()).unwrap();
    assert!(generate(corpus.path(), &[]).starts_with("wrote "));
    assert_eq!(manifest(corpus.path()), text);
}

fn refused(corpus: &Path, envs: &[(&str, &str)]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["bench", "generate", "--force", "--corpus-dir"])
        .arg(corpus)
        .env(crate::common::SHARED_BUILD, "1")
        .envs(envs.iter().copied())
        .stdin(Stdio::null())
        .output()
        .expect("run xtask");
    assert!(!output.status.success());
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn a_failed_generation_leaves_no_manifest() {
    let corpus = tempfile::tempdir().unwrap();
    generate(corpus.path(), &[]);
    let tabular = corpus.path().join("smoke").join("tabular");
    fs::remove_dir_all(&tabular).unwrap();
    fs::write(&tabular, "a file where the folder belongs").unwrap();
    let error = refused(corpus.path(), &[]);
    assert!(
        error.contains("iqleb_bench_corpus generate failed with"),
        "{error}"
    );
    assert!(!corpus.path().join("smoke").join("manifest.json").exists());
}

#[test]
fn a_failed_helper_build_is_reported() {
    let corpus = tempfile::tempdir().unwrap();
    let error = refused(corpus.path(), &[("CARGO_BUILD_TARGET", "no-such-target")]);
    assert!(
        error.contains("cargo build of iqleb_bench_corpus failed"),
        "{error}"
    );
}

#[test]
fn an_unknown_tier_or_bench_subcommand_is_refused() {
    for (args, expected) in [
        (&["generate", "--tier", "huge"][..], "unknown tier 'huge'"),
        (&["paint"], "unknown bench subcommand 'paint'"),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
            .arg("bench")
            .args(args)
            .stdin(Stdio::null())
            .output()
            .expect("run xtask");
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{args:?}");
        assert!(error.contains(expected), "{args:?}: {error}");
    }
}
