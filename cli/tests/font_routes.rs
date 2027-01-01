use crate::common::{
    core_fixture, formats_json, iqleb, run_between, run_on, stderr_of, write_file,
};
use serde_json::Value;
use std::path::PathBuf;

fn fixture(name: &str) -> PathBuf {
    core_fixture("fonts").join(name)
}

fn convert(args: &[&str]) -> std::process::Output {
    iqleb().arg("convert").args(args).output().unwrap()
}

#[test]
fn a_ttf_converts_to_woff2_and_back_with_default_names_and_identical_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("latin.ttf");
    std::fs::copy(fixture("latin.ttf"), &source).unwrap();
    let output = convert(&[source.to_str().unwrap(), "--json"]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    let result = &value["results"][0];
    assert_eq!(
        result["output"],
        dir.path().join("latin.woff2").display().to_string()
    );
    assert_eq!(result["maturity"], "beta");
    assert!(result.get("rows").is_none(), "{result}");
    assert!(stderr_of(&output).contains("docs/reference/beta-routes.md#ttf-to-woff2"));
    std::fs::remove_file(&source).unwrap();
    let output = convert(&[dir.path().join("latin.woff2").to_str().unwrap()]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(
        std::fs::read(&source).unwrap(),
        std::fs::read(fixture("latin.ttf")).unwrap()
    );
}

#[test]
fn every_registered_route_converts_through_the_binary() {
    let dir = tempfile::tempdir().unwrap();
    for (input, to) in [
        ("latin.ttf", "woff"),
        ("cff.otf", "woff2"),
        ("metadata.woff", "woff2"),
        ("metadata.woff2", "woff"),
        ("cjk.fonttools.woff", "ttf"),
        ("cff.fonttools.woff2", "otf"),
    ] {
        let out = dir.path().join(format!("{input}.{to}"));
        let output = convert(&[
            fixture(input).to_str().unwrap(),
            "--to",
            to,
            "-o",
            out.to_str().unwrap(),
        ]);
        assert!(
            output.status.success(),
            "{input} to {to}: {}",
            stderr_of(&output)
        );
        assert!(out.metadata().unwrap().len() > 100);
    }
}

#[test]
fn dropped_metadata_is_noted_and_fail_on_loss_refuses_without_writing() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("plain.ttf");
    let output = convert(&[
        fixture("metadata.woff2").to_str().unwrap(),
        "-o",
        out.to_str().unwrap(),
    ]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let text = stderr_of(&output);
    assert!(
        text.contains("extended metadata") && text.contains("private data"),
        "{text}"
    );
    let strict = dir.path().join("strict.ttf");
    let output = convert(&[
        fixture("metadata.woff").to_str().unwrap(),
        "-o",
        strict.to_str().unwrap(),
        "--fail-on-loss",
        "--json",
    ]);
    assert!(!output.status.success());
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["results"][0]["errorKind"], "fidelity-loss");
    assert!(!strict.exists());
}

#[test]
fn an_outline_mismatch_is_a_font_refusal_with_its_kind() {
    let dir = tempfile::tempdir().unwrap();
    let woff = dir.path().join("cff.woff");
    assert!(convert(&[
        fixture("cff.otf").to_str().unwrap(),
        "-o",
        woff.to_str().unwrap()
    ])
    .status
    .success());
    let out = dir.path().join("cff.ttf");
    let output = convert(&[
        woff.to_str().unwrap(),
        "-o",
        out.to_str().unwrap(),
        "--json",
    ]);
    assert!(!output.status.success());
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    let result = &value["results"][0];
    assert_eq!(result["errorKind"], "font-refused");
    assert_eq!(result["errorFields"]["refusal"], "font-outline-mismatch");
    assert!(result["errorFields"]["message"]
        .as_str()
        .unwrap()
        .contains("CFF"));
    assert!(!out.exists());
}

#[test]
fn a_collection_and_a_damaged_font_are_refused_with_different_kinds() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = std::fs::read(fixture("latin.ttf")).unwrap();
    bytes[..4].copy_from_slice(b"ttcf");
    let collection = write_file(dir.path(), "set.ttf", bytes);
    let output = convert(&[collection.to_str().unwrap(), "--json"]);
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        value["results"][0]["errorFields"]["refusal"],
        "font-collection"
    );
    let damaged = write_file(
        dir.path(),
        "cut.woff2",
        &std::fs::read(fixture("metadata.woff2")).unwrap()[..60],
    );
    let output = convert(&[damaged.to_str().unwrap(), "--json"]);
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["results"][0]["errorKind"], "read-failed");
    assert!(!dir.path().join("cut.ttf").exists());
}

#[test]
fn a_font_to_its_own_format_or_a_data_format_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    for to in ["ttf", "otf", "csv", "png"] {
        let out = dir.path().join(format!("x.{to}"));
        let output = convert(&[
            fixture("latin.ttf").to_str().unwrap(),
            "--to",
            to,
            "-o",
            out.to_str().unwrap(),
        ]);
        assert!(!output.status.success(), "{to}");
        assert!(!out.exists(), "{to}");
    }
}

#[test]
fn inspect_prints_the_font_summary_and_json_carries_it() {
    let output = run_on(&["inspect"], fixture("metadata.woff"));
    assert!(output.status.success(), "{}", stderr_of(&output));
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("outlines: TrueType"), "{text}");
    assert!(text.contains("family:  Iqleb Latin Test"), "{text}");
    assert!(text.contains("glyphs:  10"), "{text}");
    assert!(
        text.contains("metadata:") && text.contains("private data:"),
        "{text}"
    );
    let output = run_between(&["inspect"], fixture("variable.ttf"), &["--json"]);
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["family"], "font");
    assert_eq!(value["font"]["variable"], true);
    assert_eq!(value["font"]["format"], "ttf");
    assert!(value["columns"].as_array().unwrap().is_empty());
}

#[test]
fn formats_lists_exactly_the_four_font_formats_as_inputs_and_outputs() {
    let value = formats_json();
    let mut inputs: Vec<String> = value["formats"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["family"] == "font")
        .map(|entry| entry["canonicalFormat"].as_str().unwrap().to_owned())
        .collect();
    inputs.sort();
    assert_eq!(inputs, ["eot", "otc", "otf", "ttc", "ttf", "woff", "woff2"]);
    let mut outputs: Vec<String> = value["formats"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["family"] == "font")
        .flat_map(|entry| entry["allowedOutputs"].as_array().unwrap().clone())
        .map(|token| token.as_str().unwrap().to_owned())
        .collect();
    outputs.sort();
    outputs.dedup();
    assert_eq!(outputs, ["otf", "ttf", "woff", "woff2"]);
    assert_eq!(
        value["familyAvailability"]["font"]["registeredOutput"],
        true
    );
}

#[test]
fn an_eot_converts_to_ttf_with_the_fixture_bytes_and_a_compressed_one_is_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("old.eot");
    std::fs::copy(fixture("latin.eot"), &source).unwrap();
    let output = convert(&[source.to_str().unwrap()]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(
        std::fs::read(dir.path().join("old.ttf")).unwrap(),
        std::fs::read(fixture("latin.ttf")).unwrap()
    );
    let packed = dir.path().join("packed.eot");
    std::fs::copy(fixture("latin-mtx.eot"), &packed).unwrap();
    let output = convert(&[packed.to_str().unwrap(), "--json"]);
    assert!(!output.status.success());
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["results"][0]["errorKind"], "font-refused");
    assert_eq!(
        value["results"][0]["errorFields"]["refusal"],
        "font-eot-compressed"
    );
    assert!(!dir.path().join("packed.ttf").exists());
}

#[test]
fn page_all_unpacks_every_member_of_a_collection_with_numbered_names() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("pair.ttc");
    std::fs::copy(fixture("cjk-pair.ttc"), &source).unwrap();
    let output = convert(&[source.to_str().unwrap(), "--page", "all"]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let first = std::fs::read(dir.path().join("pair-001.ttf")).unwrap();
    let second = std::fs::read(dir.path().join("pair-002.ttf")).unwrap();
    assert_ne!(first, second);
    assert!(!dir.path().join("pair-003.ttf").exists());
    let again = convert(&[source.to_str().unwrap(), "--page", "all", "--skip-existing"]);
    assert!(again.status.success(), "{}", stderr_of(&again));
    let one = convert(&[
        source.to_str().unwrap(),
        "--page",
        "1",
        "-o",
        dir.path().join("one.ttf").to_str().unwrap(),
    ]);
    assert!(one.status.success(), "{}", stderr_of(&one));
    assert_eq!(std::fs::read(dir.path().join("one.ttf")).unwrap(), second);
}

#[test]
fn a_collection_without_page_writes_the_first_member_and_names_the_count() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("pair.ttc");
    std::fs::copy(fixture("cjk-pair.ttc"), &source).unwrap();
    let output = convert(&[source.to_str().unwrap(), "--json"]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(value.to_string().contains("holds 2 fonts"), "{value}");
    assert!(dir.path().join("pair.ttf").exists());
    let bad = convert(&[
        source.to_str().unwrap(),
        "--page",
        "2",
        "-o",
        dir.path().join("x.ttf").to_str().unwrap(),
    ]);
    assert!(!bad.status.success());
}

#[test]
fn page_all_on_a_mixed_collection_fails_only_the_member_the_target_cannot_hold() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("mix.ttc");
    std::fs::copy(fixture("mixed.ttc"), &source).unwrap();
    let output = convert(&[source.to_str().unwrap(), "--page", "all", "--to", "ttf"]);
    assert!(!output.status.success());
    assert!(dir.path().join("mix-001.ttf").exists());
    assert!(dir.path().join("mix-002.ttf").exists());
    assert!(!dir.path().join("mix-003.ttf").exists());
    assert!(
        stderr_of(&output).contains("font-outline-mismatch") || stderr_of(&output).contains("CFF")
    );
}
