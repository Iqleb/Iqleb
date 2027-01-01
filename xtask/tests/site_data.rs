use std::path::Path;
use std::process::{Command, Output, Stdio};

use serde_json::{json, Value};

fn site_data(file: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("gen-site-data")
        .args(args)
        .arg("--out")
        .arg(file)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn succeeds(file: &Path, args: &[&str]) {
    let output = site_data(file, args);
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn fails(file: &Path, args: &[&str]) -> String {
    let output = site_data(file, args);
    assert!(!output.status.success(), "{args:?} succeeded");
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn generated() -> (tempfile::TempDir, std::path::PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("data/formats.json");
    succeeds(&file, &[]);
    (tmp, file)
}

fn read(file: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap()
}

fn store(file: &Path, data: &Value) {
    std::fs::write(file, serde_json::to_string_pretty(data).unwrap() + "\n").unwrap();
}

#[test]
fn the_committed_site_data_is_up_to_date() {
    let committed = Path::new(env!("CARGO_MANIFEST_DIR")).join("../website/data/formats.json");
    succeeds(&committed, &["--check"]);
}

#[test]
fn the_data_follows_the_contract() {
    let (_tmp, file) = generated();
    let data = read(&file);

    assert_eq!(data["schema"], 1);
    assert_eq!(data["formats"]["csv"]["label"], "CSV");
    assert_eq!(data["formats"]["csv"]["family"], "tabular");
    assert_eq!(data["outputs"]["parquet"], "to Parquet");
    assert_eq!(
        data["extensions"]["fb2.zip"],
        json!({"format": "fb2", "since": null})
    );
    assert_eq!(
        data["extensions"]["dat"],
        json!({"format": "fwf", "option": "--fixed-widths <LAYOUT>", "since": null})
    );
    assert_eq!(data["extensions"]["html-tables"], Value::Null);
    assert_eq!(
        data["optionInputs"]["html-tables"],
        json!({
            "format": "htmltables",
            "appliesTo": ["html", "htm"],
            "option": "--from html-tables",
            "since": null
        })
    );
    assert_eq!(data["wrappers"]["extensions"]["gz"]["standalone"], true);
    assert_eq!(data["wrappers"]["extensions"]["lzma"]["standalone"], false);
    assert_eq!(data["addons"]["heic"]["platforms"], json!(["linux-x64"]));
    assert_eq!(data["addons"]["heif"]["name"], "HEIC");
    assert_eq!(data["addons"]["mp3"], Value::Null);
    assert_eq!(
        data["unsupported"]["avif"],
        json!({"name": "AVIF", "reason": "patent"})
    );
}

#[test]
fn every_target_has_a_label() {
    let (_tmp, file) = generated();
    let data = read(&file);
    let routes = data["formats"]
        .as_object()
        .unwrap()
        .values()
        .flat_map(|format| format["routes"].as_array().unwrap())
        .map(|route| &route["to"]);
    let addon_targets = data["addons"]
        .as_object()
        .unwrap()
        .values()
        .flat_map(|addon| addon["to"].as_array().unwrap());

    for target in routes.chain(addon_targets) {
        let target = target.as_str().unwrap();
        assert!(data["outputs"][target].is_string(), "{target}");
    }
}

#[test]
fn check_reports_drift_and_a_missing_file_without_writing() {
    let (tmp, file) = generated();
    succeeds(&file, &["--check"]);
    let crlf = std::fs::read_to_string(&file)
        .unwrap()
        .replace('\n', "\r\n");
    std::fs::write(&file, crlf).unwrap();
    succeeds(&file, &["--check"]);

    let mut data = read(&file);
    data["formats"]["csv"]["label"] = json!("changed");
    store(&file, &data);
    let error = fails(&file, &["--check"]);
    assert!(error.contains("drifted"), "{error}");
    assert_eq!(read(&file), data);

    let missing = tmp.path().join("absent.json");
    let error = fails(&missing, &["--check"]);
    assert!(error.contains("is missing"), "{error}");
    assert!(!missing.exists());
}

#[test]
fn regeneration_keeps_since_and_gives_new_keys_null() {
    let (_tmp, file) = generated();
    let mut data = read(&file);
    data["extensions"]["csv"]["since"] = json!("0.1.0");
    data["wrappers"]["extensions"]["gz"]["since"] = json!("0.2.0");
    data["extensions"].as_object_mut().unwrap().remove("tsv");
    store(&file, &data);

    succeeds(&file, &[]);

    let data = read(&file);
    assert_eq!(data["extensions"]["csv"]["since"], "0.1.0");
    assert_eq!(data["wrappers"]["extensions"]["gz"]["since"], "0.2.0");
    assert_eq!(data["extensions"]["tsv"]["since"], Value::Null);
}

#[test]
fn release_stamps_only_unreleased_keys() {
    let (_tmp, file) = generated();
    let mut data = read(&file);
    data["extensions"]["csv"]["since"] = json!("0.1.0");
    store(&file, &data);

    succeeds(&file, &["--release", "0.2.0"]);

    let data = read(&file);
    assert_eq!(data["extensions"]["csv"]["since"], "0.1.0");
    for entry in [
        &data["extensions"]["tsv"],
        &data["optionInputs"]["html-tables"],
        &data["wrappers"]["extensions"]["lzma"],
        &data["addons"]["aac"],
    ] {
        assert_eq!(entry["since"], "0.2.0");
    }
    succeeds(&file, &["--check"]);
    succeeds(&file, &["--check-released", "0.2.0"]);
    succeeds(&file, &["--check-released", "0.10.0"]);
}

#[test]
fn check_released_names_unreleased_and_newer_keys() {
    let (_tmp, file) = generated();
    let error = fails(&file, &["--check-released", "1.0.0"]);
    assert!(error.contains("extensions.csv (no release)"), "{error}");

    succeeds(&file, &["--release", "0.10.0"]);
    let error = fails(&file, &["--check-released", "0.9.0"]);
    assert!(error.contains("addons.heic (since 0.10.0)"), "{error}");
}

#[test]
fn bad_arguments_are_refused_without_writing() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("formats.json");
    for args in [
        &["--release", "1.0"][..],
        &["--release", "v1.0.0"],
        &["--release", "1.0.+1"],
        &["--check-released", "1.0.0-rc.1"],
        &["--check", "--release", "1.0.0"],
        &["--bogus"],
    ] {
        fails(&file, args);
    }
    assert!(!file.exists());
}

#[test]
fn an_unreadable_previous_file_is_not_overwritten() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("formats.json");
    std::fs::write(&file, "{").unwrap();
    fails(&file, &[]);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{");
}
