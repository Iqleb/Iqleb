#![cfg(target_os = "linux")]

use std::io::BufRead;

use serde_json::Value;

use crate::addon_conversion::Home;
use crate::addon_interrupt::interrupt;
use crate::common::stderr_of;

const FOLDER: &str = "data/iqleb/addons/example-photo";
const CHECKS: [&str; 11] = [
    "cancel-after-hello",
    "cancel-at-start",
    "cancel-while-working",
    "convert",
    "damaged-input",
    "deterministic",
    "inspect",
    "little-memory",
    "malformed-hello",
    "malformed-job",
    "oversized-hello",
];

fn author(flaw: &str) -> Home {
    let home = Home::new(&format!("author {flaw}"));
    std::fs::create_dir(home.at("samples")).unwrap();
    std::fs::copy(home.at("photo.heic"), home.at("samples/photo.heic")).unwrap();
    home
}

fn with_one_route(home: &Home) {
    let path = home.at(FOLDER).join("addon.json");
    let mut manifest: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    manifest["routes"].as_array_mut().unwrap().truncate(1);
    std::fs::write(path, manifest.to_string()).unwrap();
}

fn checked(home: &Home) -> Value {
    home.json(&["addons", "check", FOLDER, "--samples", "samples", "--json"])
}

fn named(report: &Value, result: &str) -> Vec<String> {
    let mut names: Vec<_> = report["checks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|check| check["result"] == result)
        .map(|check| check["check"].as_str().unwrap().to_string())
        .collect();
    names.sort();
    names.dedup();
    names
}

#[test]
fn a_well_behaved_addon_passes_every_check() {
    let home = author("none");
    std::fs::copy(home.at("song.wav"), home.at("samples/song.wav")).unwrap();
    let report = checked(&home);
    assert_eq!(report["passed"], true, "{report:#}");
    let mut passed = named(&report, "pass");
    passed.retain(|name| !["hello", "manifest", "sandbox"].contains(&name.as_str()));
    assert_eq!(passed, CHECKS, "{report:#}");

    let output = home.run(&["addons", "check", FOLDER, "--samples", "samples"]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("pass  convert"), "{text}");
    assert!(!text.contains("FAIL"), "{text}");
}

#[test]
fn every_flaw_fails_its_own_check() {
    for (flaw, failing) in [
        ("silent", &["hello"][..]),
        ("cut-output", &["convert"]),
        ("never-the-same", &["deterministic"]),
        ("takes-anything", &["damaged-input"]),
        (
            "ignores-cancel",
            &["cancel-after-hello", "cancel-while-working"],
        ),
        (
            "goes-on",
            &["malformed-hello", "malformed-job", "oversized-hello"],
        ),
    ] {
        let home = author(flaw);
        with_one_route(&home);
        let report = checked(&home);
        assert_eq!(report["passed"], false, "{flaw}");
        assert_eq!(named(&report, "fail"), failing, "{flaw}: {report:#}");
    }
}

#[test]
fn an_addon_that_reports_nothing_was_not_cancelled_while_it_worked() {
    let home = author("quiet");
    with_one_route(&home);
    let report = checked(&home);
    assert_eq!(report["passed"], true, "{report:#}");
    assert_eq!(named(&report, "warn"), ["cancel-while-working"]);
}

#[test]
fn an_addon_without_a_conversion_iqleb_uses_fails() {
    let home = author("none");
    with_one_route(&home);
    let path = home.at(FOLDER).join("addon.json");
    let manifest = std::fs::read_to_string(&path).unwrap();
    std::fs::write(path, manifest.replace("\"heic\"", "\"xyz\"")).unwrap();
    assert_eq!(named(&checked(&home), "fail"), ["convert"]);
}

#[test]
fn an_interrupt_ends_the_check_and_leaves_nothing_behind() {
    let home = author("ignores-cancel");
    std::fs::create_dir(home.at("tmp")).unwrap();
    let mut check = home
        .command(&["addons", "check", FOLDER, "--samples", "samples"])
        .env("TMPDIR", home.at("tmp"))
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = std::io::BufReader::new(check.stdout.take().unwrap()).lines();
    assert!(lines.any(|line| line.unwrap().contains("hello")));
    interrupt(&check);
    let output = check.wait_with_output().unwrap();
    assert!(stderr_of(&output).contains("cancelled"), "{output:?}");
    assert_eq!(std::fs::read_dir(home.at("tmp")).unwrap().count(), 0);
}

#[test]
fn a_changed_file_fails_before_anything_starts() {
    let home = author("none");
    std::fs::write(home.at(FOLDER).join("good.png"), "changed").unwrap();
    let report = checked(&home);
    assert_eq!(named(&report, "fail"), ["manifest"]);
    assert_eq!(report["checks"].as_array().unwrap().len(), 1);
}

#[test]
fn a_conversion_without_a_sample_fails_and_the_exit_status_says_so() {
    let home = author("none");
    let output = home.run(&["addons", "check", FOLDER, "--samples", "samples"]);
    assert!(!output.status.success());
    assert!(
        stderr_of(&output).contains("1 check failed."),
        "{}",
        stderr_of(&output)
    );
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("there is no sample file for wav"), "{text}");
}

#[test]
fn nothing_is_checked_while_addons_are_off() {
    let home = author("none");
    assert!(home.run(&["addons", "off"]).status.success());
    let output = home.run(&["addons", "check", FOLDER, "--samples", "samples"]);
    assert!(stderr_of(&output).contains("Add-ons are off"));
    assert!(output.stdout.is_empty());
}
