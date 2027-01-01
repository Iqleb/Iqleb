use super::super::{command_stdout, print_summary, run_step, Outcome, Profile, StepResult};
use super::*;
use crate::preflight::tests::git_fixture::git_in;

fn lines_for(output: &str) -> Vec<String> {
    let mut collector = Collector::default();
    for line in output.lines() {
        collector.push_line(line);
    }
    collector.lines()
}

fn failing_binary(path: &str, names: impl Iterator<Item = String>) -> String {
    let mut text = format!("     Running {path} (target/debug/deps/x-1)\n\nrunning 3 tests\n");
    for name in names {
        text.push_str(&format!("test {name} ... FAILED\n"));
    }
    text.push_str("\ntest result: FAILED. 0 passed; 3 failed\n");
    text
}

#[test]
fn a_run_with_no_failed_lines_yields_the_no_names_notice() {
    let passing =
        "     Running tests/a.rs (target/debug/deps/a-1)\ntest ok_one ... ok\ntest result: ok.\n";
    assert_eq!(lines_for(passing), vec![format!("{LINE_PREFIX}{NO_NAMES}")]);
}

#[test]
fn one_failure_is_qualified_by_its_binary() {
    let output = failing_binary(
        "core/tests/sqlite.rs",
        ["wal_refused".to_string()].into_iter(),
    );
    assert_eq!(
        lines_for(&output),
        vec![format!("{LINE_PREFIX}core/tests/sqlite.rs::wal_refused")]
    );
}

#[test]
fn unittests_prefix_is_dropped_from_the_binary() {
    let output =
        "     Running unittests src/lib.rs (target/debug/deps/x-1)\ntest a::b ... FAILED\n";
    assert_eq!(
        lines_for(output),
        vec![format!("{LINE_PREFIX}src/lib.rs::a::b")]
    );
}

#[test]
fn failures_in_two_binaries_are_both_listed_in_order() {
    let output = format!(
        "{}{}",
        failing_binary("core/tests/one.rs", ["first".to_string()].into_iter()),
        failing_binary("src-tauri/tests/two.rs", ["second".to_string()].into_iter())
    );
    assert_eq!(
        lines_for(&output),
        vec![
            format!("{LINE_PREFIX}core/tests/one.rs::first"),
            format!("{LINE_PREFIX}src-tauri/tests/two.rs::second"),
        ]
    );
}

#[test]
fn twenty_five_failures_print_twenty_names_and_the_omitted_count() {
    let output = failing_binary("core/tests/many.rs", (0..25).map(|n| format!("t{n:02}")));
    let lines = lines_for(&output);
    assert_eq!(lines.len(), 21);
    assert_eq!(lines[0], format!("{LINE_PREFIX}core/tests/many.rs::t00"));
    assert_eq!(lines[19], format!("{LINE_PREFIX}core/tests/many.rs::t19"));
    assert_eq!(
        lines[20],
        format!("{LINE_PREFIX}+5 more in core/tests/many.rs; 25 total")
    );
}

#[test]
fn exactly_twenty_failures_report_no_omission() {
    let output = failing_binary("core/tests/many.rs", (0..20).map(|n| format!("t{n:02}")));
    let lines = lines_for(&output);
    assert_eq!(lines.len(), 20);
    assert!(lines.iter().all(|line| !line.contains("more in")));
}

#[test]
fn the_cap_applies_to_each_binary_separately() {
    let output = format!(
        "{}{}",
        failing_binary("a.rs", (0..22).map(|n| format!("x{n}"))),
        failing_binary("b.rs", (0..21).map(|n| format!("y{n}")))
    );
    let lines = lines_for(&output);
    assert_eq!(lines.len(), 42);
    assert_eq!(lines[20], format!("{LINE_PREFIX}+2 more in a.rs; 22 total"));
    assert_eq!(lines[41], format!("{LINE_PREFIX}+1 more in b.rs; 21 total"));
}

#[test]
fn a_doctest_failure_is_qualified_by_its_crate() {
    let output = "   Doc-tests iqleb_core\n\nrunning 2 tests\ntest src/lib.rs - convert (line 12) ... FAILED\ntest src/lib.rs - other (line 3) ... ok\n";
    assert_eq!(
        lines_for(output),
        vec![format!(
            "{LINE_PREFIX}doc-tests iqleb_core::src/lib.rs - convert (line 12)"
        )]
    );
}

#[test]
fn a_compile_error_has_no_names_and_says_so() {
    let output = "   Compiling iqleb-core v0.1.0\nerror[E0425]: cannot find value `x`\nerror: could not compile `iqleb-core` (test \"a\") due to 1 previous error\n";
    assert_eq!(
        lines_for(output),
        vec![format!(
            "{LINE_PREFIX}no failing test names found; see the log"
        )]
    );
}

#[test]
fn a_timeout_without_finished_tests_has_no_names() {
    let output = "     Running tests/slow.rs (target/debug/deps/slow-1)\nrunning 1 test\ntest slow_one has been running for over 60 seconds\n";
    assert_eq!(lines_for(output), vec![format!("{LINE_PREFIX}{NO_NAMES}")]);
}

#[test]
fn a_timeout_after_a_failure_keeps_the_names_found_so_far() {
    let output = format!(
        "{}     Running tests/slow.rs (target/debug/deps/slow-1)\ntest slow_one has been running for over 60 seconds\n",
        failing_binary("tests/early.rs", ["broke".to_string()].into_iter())
    );
    assert_eq!(
        lines_for(&output),
        vec![format!("{LINE_PREFIX}tests/early.rs::broke")]
    );
}

#[test]
fn output_lines_that_merely_end_in_failed_are_not_names() {
    let output =
        "     Running tests/a.rs (x)\nsome output test x ... FAILED\nassertion failed: FAILED\n";
    assert_eq!(lines_for(output), vec![format!("{LINE_PREFIX}{NO_NAMES}")]);
}

#[test]
fn detail_lines_are_recovered_from_an_error_message() {
    let error = format!(
        "`cargo test` exited with code 101\n{LINE_PREFIX}a.rs::x\n{LINE_PREFIX}+1 more in a.rs; 2 total"
    );
    assert_eq!(
        detail_lines(&error),
        vec![
            format!("{LINE_PREFIX}a.rs::x"),
            format!("{LINE_PREFIX}+1 more in a.rs; 2 total")
        ]
    );
    assert!(detail_lines("`cargo fmt` exited with code 1").is_empty());
}

fn isolated_cargo_envs(root: &Path) -> [(&'static str, String); 2] {
    let target = root.join("target").to_string_lossy().into_owned();
    [
        ("CARGO_TARGET_DIR", target.clone()),
        ("CARGO_BUILD_BUILD_DIR", target),
    ]
}

#[test]
fn isolated_cargo_envs_sets_target_and_build_dir() {
    let root = Path::new("scratch-root");
    let expected = root.join("target").to_string_lossy().into_owned();
    assert_eq!(
        isolated_cargo_envs(root),
        [
            ("CARGO_TARGET_DIR", expected.clone()),
            ("CARGO_BUILD_BUILD_DIR", expected),
        ]
    );
}

#[test]
fn a_real_cargo_run_streams_and_names_failures_from_both_pipes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(root.join("tests")).unwrap();
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"scratch\"\nversion = \"0.0.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::write(
        root.join("src/lib.rs"),
        "/// ```\n/// assert!(false);\n/// ```\npub fn f() {}\n",
    )
    .unwrap();
    std::fs::write(
        root.join("tests/it.rs"),
        "#[test]\nfn passes() {}\n#[test]\nfn fails() { assert!(false); }\n",
    )
    .unwrap();
    let owned_envs = isolated_cargo_envs(root);
    let envs: Vec<(&str, &str)> = owned_envs.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let mut streamed = Vec::new();
    let error = run_collecting(
        root,
        &["test", "--no-fail-fast", "--offline"],
        &envs,
        &mut streamed,
    )
    .expect_err("failing tests fail the step");
    let streamed = String::from_utf8_lossy(&streamed);
    assert!(streamed.contains("test fails ... FAILED"), "{streamed}");
    assert!(streamed.contains("Doc-tests scratch"), "{streamed}");
    assert!(error.contains("exited with code 101"), "{error}");
    let details = detail_lines(&error);
    let it = Path::new("tests").join("it.rs");
    let lib = Path::new("src").join("lib.rs");
    assert!(
        details.contains(&format!("{LINE_PREFIX}{}::fails", it.display())),
        "{error}"
    );
    assert!(
        details.iter().any(|line| line.starts_with(&format!(
            "{LINE_PREFIX}doc-tests scratch::{}",
            lib.display()
        ))),
        "{error}"
    );
}

#[test]
fn a_real_cargo_run_that_passes_is_ok() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"scratch\"\nversion = \"0.0.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::write(root.join("src/lib.rs"), "pub fn f() {}\n").unwrap();
    let owned_envs = isolated_cargo_envs(root);
    let envs: Vec<(&str, &str)> = owned_envs.iter().map(|(k, v)| (*k, v.as_str())).collect();
    assert!(run_collecting(root, &["test", "--offline"], &envs, &mut Vec::new()).is_ok());
}

#[test]
fn a_failed_step_keeps_the_detail_lines_of_its_error() {
    let mut results = Vec::new();
    run_step(&mut results, "test", None, || {
        Err(format!(
            "`cargo test` exited with code 101\n{LINE_PREFIX}a.rs::x"
        ))
    });
    assert_eq!(results[0].detail, vec![format!("{LINE_PREFIX}a.rs::x")]);
    run_step(&mut results, "fmt", None, || {
        Err("plain failure".to_string())
    });
    assert!(results[1].detail.is_empty());
    run_step(&mut results, "ok", None, || Ok(()));
    assert!(results[2].detail.is_empty());
}

#[test]
fn the_saved_summary_lists_detail_lines_under_the_failing_step() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let git = |args: &[&str]| git_in(root, args);
    git(&["init", "-q"]);
    git(&["commit", "-q", "--allow-empty", "-m", "c"]);
    let head = command_stdout(root, "git", &["rev-parse", "HEAD"]);
    let results = [
        StepResult {
            elapsed_secs: 0.1,
            ..StepResult::untimed("fmt", Outcome::Pass)
        },
        StepResult {
            detail: vec![format!("{LINE_PREFIX}a.rs::x")],
            ..StepResult::untimed("test", Outcome::Fail)
        },
        StepResult::untimed("deny", Outcome::Fail),
    ];
    print_summary(Profile::Full, root, &head, "(unavailable)", &results);
    let name = std::fs::read_dir(root.join(".git"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .find(|name| name.starts_with("iqleb-preflight-"))
        .unwrap();
    let text = std::fs::read_to_string(root.join(".git").join(name)).unwrap();
    assert!(text.contains("PASS  fmt  (0.1s)\nFAIL  test\n      failed: a.rs::x\nFAIL  deny\n"));
}
