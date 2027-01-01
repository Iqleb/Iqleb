use std::fs;

use serde_json::{json, Value};
use tempfile::TempDir;

use super::{cached, helper_build, manifest, parse, FIXTURES, GENERATOR_VERSION, SEED};

const ABC_SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

fn reported() -> Value {
    let entries: Vec<Value> = FIXTURES
        .iter()
        .map(|id| {
            json!({
                "id": id,
                "family": "tabular",
                "format": "csv",
                "relative_path": id,
                "expected": {"rows": 1},
            })
        })
        .collect();
    json!({
        "generator_version": GENERATOR_VERSION,
        "tier": "smoke",
        "seed": SEED,
        "entries": entries,
    })
}

fn corpus() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    for id in FIXTURES {
        fs::write(dir.path().join(id), "abc").unwrap();
    }
    let text = manifest(dir.path(), "smoke", &reported()).unwrap();
    fs::write(dir.path().join("manifest.json"), text).unwrap();
    dir
}

#[test]
fn a_manifest_records_each_fixture_on_disk() {
    let dir = corpus();
    let text = fs::read_to_string(dir.path().join("manifest.json")).unwrap();
    let document: Value = serde_json::from_str(&text).unwrap();
    let fixtures = document["fixtures"].as_array().unwrap();
    assert_eq!(fixtures.len(), FIXTURES.len());
    for (fixture, id) in fixtures.iter().zip(FIXTURES) {
        assert_eq!(
            fixture,
            &json!({
                "id": id,
                "family": "tabular",
                "format": "csv",
                "relative_path": id,
                "bytes": 3,
                "sha256": ABC_SHA256,
                "expected": {"rows": 1},
            })
        );
    }
}

#[test]
fn a_manifest_with_one_changed_field_is_not_reused() {
    let dir = corpus();
    assert!(cached(dir.path(), "smoke"));
    let path = dir.path().join("manifest.json");
    let original: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    for (field, value) in [
        ("/schema_version", json!("other")),
        ("/generator_version", json!("other")),
        ("/tier", json!("large")),
        ("/seed", json!(1)),
        ("/fixtures/0/id", json!("other")),
        ("/fixtures/0/relative_path", Value::Null),
        ("/fixtures/0/bytes", json!(4)),
        ("/fixtures/0/sha256", json!("0")),
    ] {
        let mut changed = original.clone();
        *changed.pointer_mut(field).unwrap() = value;
        fs::write(&path, changed.to_string()).unwrap();
        assert!(!cached(dir.path(), "smoke"), "{field}");
    }
    fs::write(&path, "{").unwrap();
    assert!(!cached(dir.path(), "smoke"));
    fs::remove_file(&path).unwrap();
    assert!(!cached(dir.path(), "smoke"));
}

#[test]
fn a_fixture_changed_at_the_same_size_is_not_reused() {
    let dir = corpus();
    fs::write(dir.path().join(FIXTURES[0]), "abd").unwrap();
    assert!(!cached(dir.path(), "smoke"));
}

#[test]
fn a_helper_that_reports_another_corpus_is_refused() {
    let dir = corpus();
    for (field, value) in [
        ("generator_version", json!("other")),
        ("seed", json!(1)),
        ("tier", json!("large")),
        ("entries", json!([])),
    ] {
        let mut changed = reported();
        changed[field] = value;
        assert!(manifest(dir.path(), "smoke", &changed).is_err(), "{field}");
    }
}

#[test]
fn an_unknown_tier_or_flag_is_a_usage_error() {
    for args in [["--tier", "huge"], ["--tier", "--force"], ["--size", "1"]] {
        let args = args.map(String::from);
        assert!(parse(&args).is_err(), "{args:?}");
    }
}

#[test]
fn a_benchmark_builds_the_helper_in_release_and_a_test_takes_it_from_the_test_build() {
    let release = "build --release --locked -p iqleb-bench --bin iqleb_bench_corpus";
    assert_eq!(helper_build(false).join(" "), release);
    let shared = helper_build(true);
    assert!(shared.starts_with(crate::preflight::FULL_TEST_ARGS));
    assert!(!shared.contains(&"--release"));
}
