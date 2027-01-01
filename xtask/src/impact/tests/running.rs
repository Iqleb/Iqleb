#![cfg(unix)]

use std::path::Path;
use std::process::Command;

use super::super::run::run_tests;
use crate::preflight::test_lanes::{Binary, Lanes};

fn program(dir: &Path, name: &str, script: &str) -> Binary {
    let written = Command::new("sh")
        .current_dir(dir)
        .args([
            "-c",
            "printf '#!/bin/sh\\n%s\\n' \"$1\" > $2 && chmod +x $2",
        ])
        .args(["sh", script, name])
        .status();
    assert!(written.unwrap().success());
    Binary {
        package: "core".to_string(),
        version: "1.0.0".to_string(),
        name: name.to_string(),
        unit: false,
        exe: dir.join(name),
        manifest: dir.join("Cargo.toml"),
        source: format!("tests/{name}.rs"),
    }
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

#[test]
fn each_program_runs_exactly_its_named_tests_and_a_failed_one_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let chosen = vec![
        (
            program(dir.path(), "good", "echo good $RUST_TEST_THREADS $*"),
            names(&["one", "two"]),
        ),
        (
            program(dir.path(), "bad", "echo bad $*; exit 1"),
            names(&["three"]),
        ),
    ];
    for (pool, rules) in [(1, false), (2, true)] {
        let mut out = Vec::new();
        let lanes = Lanes { pool, rules };
        let failed = run_tests(chosen.clone(), Some(3), &lanes, &mut out);
        assert_eq!(failed, ["core bad"]);
        let out = String::from_utf8(out).unwrap();
        assert!(
            out.contains("good 3 --exact one two --test-threads 3\n"),
            "{out}"
        );
        assert!(
            out.contains("bad --exact three --test-threads 3\n"),
            "{out}"
        );
    }
}

#[test]
fn a_failure_in_any_call_of_a_long_list_fails_the_program() {
    let dir = tempfile::tempdir().unwrap();
    let script = "case \"$*\" in *a_test_0*) echo first; exit 1;; *) echo later;; esac";
    let many: Vec<String> = (0..2000)
        .map(|at| format!("module::a_test_{at}_"))
        .collect();
    let chosen = vec![(program(dir.path(), "t", script), many)];
    let lanes = Lanes {
        pool: 1,
        rules: false,
    };
    let mut out = Vec::new();
    let failed = run_tests(chosen, None, &lanes, &mut out);
    assert_eq!(failed, ["core t"]);
    let out = String::from_utf8(out).unwrap();
    assert!(out.contains("first") && out.contains("later"), "{out}");
}
