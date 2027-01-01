use super::*;
use std::path::Path;
use std::process::Command;

const CHILD: &str = "IQLEB_BUDGET_SOURCE_CHILD";
const TEST: &str = "read::guard::budget_source::budget_source_child";
const FALLBACK_CHILD: &str = "IQLEB_BUDGET_FALLBACK_CHILD";
const FALLBACK_TEST: &str = "read::guard::budget_source::fallback_child";

pub(super) fn run_child(test: &str, variable: &str, value: &str, budget: &str) {
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .env(variable, value)
        .env("IQLEB_MEMORY_BUDGET_MB", budget)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{value} {budget:?}: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn assert_measured_budget() {
    let measured = measured_memory_budget().unwrap_or(MIN_DECOMPRESSED_BYTES);
    let seen = memory_budget();
    let tolerance = measured / 8;
    assert!(seen.abs_diff(measured) <= tolerance, "{seen} vs {measured}");
    assert!(seen >= MIN_DECOMPRESSED_BYTES);
}

#[test]
fn default_budget_is_the_unchanged_measured_value() {
    if std::env::var_os("IQLEB_MEMORY_BUDGET_MB").is_some() {
        return;
    }
    assert_measured_budget();
}

#[test]
fn budget_source_child() {
    let Some(megabytes) = std::env::var_os(CHILD).and_then(|value| value.into_string().ok()) else {
        return;
    };
    let bytes = megabytes.parse::<u64>().unwrap() * 1024 * 1024;
    assert_eq!(memory_budget(), bytes);
    assert_eq!(acquire_legacy_memory_budget().bytes(), bytes);
    assert_eq!(
        crate::convert::resources::process_resources().limits().1 as u64,
        bytes
    );
    assert_eq!(crate::convert::resources::memory_share() as u64, bytes);
    assert_eq!(Budget::for_conversion(Path::new("a.xlsx")).limit(), bytes);
}

#[test]
fn memory_variable_governs_every_budget_source() {
    for (megabytes, raw) in [
        ("1", "1"),
        ("16", "16"),
        ("63", "63"),
        ("64", "64"),
        ("300", "300"),
        ("300", " 300 "),
    ] {
        run_child(TEST, CHILD, megabytes, raw);
    }
}

#[test]
fn invalid_variable_values_fall_back_to_the_measured_budget() {
    for value in [
        "",
        "0",
        "abc",
        "-5",
        "99999999999999999999",
        "17592186044416",
        "17592186044417",
    ] {
        run_child(FALLBACK_TEST, FALLBACK_CHILD, "1", value);
    }
}

#[test]
fn fallback_child() {
    if std::env::var_os(FALLBACK_CHILD).is_none() {
        return;
    }
    assert_measured_budget();
}

#[test]
fn unreadable_host_memory_leaves_the_sixty_four_mib_floor() {
    assert_eq!(memory_budget_from(None, || None), 64 * 1024 * 1024);
    assert_eq!(MIN_DECOMPRESSED_BYTES, 64 * 1024 * 1024);
}

#[test]
fn configured_memory_wins_and_the_measurement_is_not_taken() {
    assert_eq!(
        memory_budget_from(Some(16 * 1024 * 1024), || panic!("measured")),
        16 * 1024 * 1024
    );
    assert_eq!(memory_budget_from(None, || Some(7)), 7);
}
