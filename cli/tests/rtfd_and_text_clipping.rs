use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::common::{formats_json, iqleb, run_with_stdin, stderr_of};

fn seed_clipping(name: &str) -> Vec<u8> {
    fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../core/fuzz/corpus/text_clipping_import")
            .join(name),
    )
    .unwrap()
}

#[test]
fn rtfd_bundle_converts_and_announces_beta_route() {
    let dir = tempfile::tempdir().unwrap();
    let bundle = dir.path().join("note.rtfd");
    fs::create_dir(&bundle).unwrap();
    fs::write(bundle.join("TXT.rtf"), br"{\rtf1\ansi Hello CLI RTFD}").unwrap();

    for (to, ext, anchor) in [
        ("docx", "docx", "rtfd-to-docx"),
        ("markdown", "md", "rtfd-to-markdown"),
        ("plain-text", "txt", "rtfd-to-plain-text"),
    ] {
        let out = dir.path().join(format!("out.{ext}"));
        let output = iqleb()
            .args([
                "convert",
                bundle.to_str().unwrap(),
                "--to",
                to,
                "-o",
                out.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        let stderr = stderr_of(&output);
        assert!(output.status.success(), "{to}: {stderr}");
        assert!(
            stderr.contains(&format!("docs/reference/beta-routes.md#{anchor}")),
            "{to}: {stderr}"
        );
        assert!(out.exists(), "{to}");
    }

    let md = fs::read_to_string(dir.path().join("out.md")).unwrap();
    assert!(md.contains("Hello CLI RTFD"), "{md}");
}

#[test]
fn glob_walk_keeps_rtfd_bundle_as_one_input_without_descending_into_txt_rtf() {
    let dir = tempfile::tempdir().unwrap();
    let bundle = dir.path().join("sample.rtfd");
    fs::create_dir(&bundle).unwrap();
    fs::write(bundle.join("TXT.rtf"), br"{\rtf1\ansi Inside bundle}").unwrap();
    let out_dir = dir.path().join("out");
    fs::create_dir(&out_dir).unwrap();

    let pattern = format!("{}/**/*.rtfd", dir.path().display());
    let output = iqleb()
        .args([
            "convert",
            &pattern,
            "--to",
            "markdown",
            "--output-dir",
            out_dir.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", stderr_of(&output));
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["results"].as_array().unwrap().len(), 1, "{value}");

    let rtf_pattern = format!("{}/**/*.rtf", dir.path().display());
    let none = iqleb()
        .args(["convert", &rtf_pattern, "--dry-run"])
        .output()
        .unwrap();
    assert!(!none.status.success());
    assert!(
        stderr_of(&none).contains("No files match"),
        "{}",
        stderr_of(&none)
    );
}

#[test]
fn text_clipping_converts_and_announces_beta_route() {
    let dir = tempfile::tempdir().unwrap();
    for seed in ["01_bplist_utf8.textclipping", "06_xml_string.textclipping"] {
        let input = dir.path().join(seed);
        fs::write(&input, seed_clipping(seed)).unwrap();
        let out = dir.path().join(format!("{seed}.txt"));
        let output = iqleb()
            .args([
                "convert",
                input.to_str().unwrap(),
                "--to",
                "plain-text",
                "-o",
                out.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        let stderr = stderr_of(&output);
        assert!(output.status.success(), "{seed}: {stderr}");
        assert!(
            stderr.contains("docs/reference/beta-routes.md#text-clipping-to-plain-text"),
            "{seed}: {stderr}"
        );
    }
}

#[test]
fn formats_json_lists_rtfd_and_text_clipping_as_beta() {
    let value = formats_json();
    let formats = value["formats"].as_array().unwrap();
    for name in ["rtfd", "text-clipping"] {
        let entry = formats
            .iter()
            .find(|entry| entry["canonicalFormat"] == name)
            .unwrap_or_else(|| panic!("{name} missing from formats --json"));
        assert_eq!(entry["family"], "document", "{entry}");
        assert_eq!(entry["inputOnly"], true, "{entry}");
        let maturities = entry["maturity"].as_array().unwrap();
        assert_eq!(maturities.len(), 3, "{entry}");
        assert!(maturities.iter().all(|m| m == "beta"), "{entry}");
    }
}

#[test]
fn text_clipping_converts_from_stdin_to_plain_text() {
    let output = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "text-clipping",
            "--to",
            "plain-text",
        ],
        seed_clipping("06_xml_string.textclipping"),
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("XML text"), "{stdout}");
}
