use super::super::step_timing::{elapsed_label, Timing, SLOWEST_PREFIX};
use super::git_fixture::{git_in, saved_summary as saved_text};
use super::*;

fn timing_for(lines: &[(&str, f64)]) -> Timing {
    let mut timing = Timing::default();
    for (line, at) in lines {
        timing.push_line(line, *at);
    }
    timing
}

fn timing_of(binaries: &[(&str, &str, &str)]) -> Timing {
    let mut timing = Timing::default();
    for (source, binary, secs) in binaries {
        let path = format!("target/debug/deps/{binary}-0123456789abcdef");
        timing.push_line(&format!("     Running {source} ({path})"), 0.0);
        timing.push_line(
            &format!("test result: ok. 1 passed; finished in {secs}s"),
            0.0,
        );
    }
    timing
}

fn slowest(name: &str, secs: &str) -> String {
    format!("{SLOWEST_PREFIX}{name} {secs} s")
}

const RECORDED: &[(&str, f64)] = &[
    ("   Compiling iqleb-core v0.1.0", 1.0),
    (
        "    Finished `test` profile [unoptimized] target(s) in 312.40s",
        312.4,
    ),
    (
        "     Running unittests src/lib.rs (target/debug/deps/iqleb_core-0123456789abcdef)",
        312.5,
    ),
    (
        "test result: ok. 10 passed; 0 failed; finished in 1.50s",
        314.0,
    ),
    (
        "     Running tests/integration/main.rs (target/debug/deps/integration-fedcba9876543210)",
        314.1,
    ),
    (
        "test result: ok. 900 passed; 0 failed; finished in 700.25s",
        1014.4,
    ),
    (
        "     Running tests/sqlite.rs (target/debug/deps/sqlite-0011223344556677)",
        1014.5,
    ),
    (
        "test result: FAILED. 1 passed; 2 failed; finished in 90.00s",
        1104.5,
    ),
    ("   Doc-tests iqleb_core", 1104.6),
    (
        "test result: ok. 3 passed; 0 failed; finished in 0.40s",
        1105.0,
    ),
];

#[test]
fn the_build_ends_at_the_finished_line_and_binaries_are_ranked_by_seconds() {
    let timing = timing_for(RECORDED);
    assert_eq!(timing.build_secs(), Some(312.4));
    assert_eq!(
        timing.slowest_lines(),
        vec![
            slowest("integration", "700.2"),
            slowest("sqlite", "90.0"),
            slowest("iqleb_core", "1.5"),
            slowest("doc-tests iqleb_core", "0.4"),
        ]
    );
}

#[test]
fn a_binary_with_several_result_lines_takes_the_last_one_before_the_next_binary() {
    let timing = timing_for(&[
        (
            "     Running tests/integration/main.rs (target/debug/deps/integration-fedcba9876543210)",
            0.0,
        ),
        ("test result: ok. 1 passed; finished in 0.05s", 1.0),
        ("test result: ok. 1990 passed; finished in 195.00s", 196.0),
        ("   Doc-tests iqleb_core", 196.1),
        ("test result: ok. 3 passed; finished in 0.40s", 196.5),
        ("test result: ok. 4 passed; finished in 0.60s", 196.7),
        (
            "     Running tests/sqlite.rs (target/debug/deps/sqlite-0011223344556677)",
            196.8,
        ),
        ("test result: ok. 2 passed; finished in 2.00s", 198.8),
    ]);
    assert_eq!(
        timing.slowest_lines(),
        vec![
            slowest("integration", "195.0"),
            slowest("sqlite", "2.0"),
            slowest("doc-tests iqleb_core", "0.6"),
        ]
    );
}

#[test]
fn only_the_five_slowest_binaries_are_listed() {
    let mut timing = Timing::default();
    for n in 0..8 {
        timing.push_line(
            &format!("Running tests/b{n}.rs (target/debug/deps/b{n}-0123456789abcdef)"),
            0.0,
        );
        timing.push_line(
            &format!("test result: ok. 1 passed; finished in {n}.00s"),
            0.0,
        );
    }
    let lines = timing.slowest_lines();
    assert_eq!(lines.len(), 5);
    assert_eq!(lines[0], slowest("b7", "7.0"));
    assert_eq!(lines[4], slowest("b3", "3.0"));
}

#[test]
fn a_log_with_no_finished_line_has_no_build_split() {
    let timing = timing_for(&[
        ("   Compiling iqleb-core v0.1.0", 1.0),
        ("error: could not compile `iqleb-core`", 5.0),
    ]);
    assert_eq!(timing.build_secs(), None);
    assert!(timing.slowest_lines().is_empty());
    assert_eq!(elapsed_label(5.0, None), "5.0s");
}

#[test]
fn the_first_finished_line_ends_the_build() {
    let timing = timing_for(&[
        ("    Finished `test` profile target(s) in 10.00s", 10.0),
        ("    Finished `test` profile target(s) in 0.10s", 60.0),
    ]);
    assert_eq!(timing.build_secs(), Some(10.0));
}

#[test]
fn windows_paths_and_exe_suffixes_name_the_binary() {
    let timing = timing_for(&[
        (
            r"     Running tests\sqlite.rs (target\debug\deps\sqlite-0011223344556677.exe)",
            0.0,
        ),
        ("test result: ok. 1 passed; finished in 2.00s", 0.0),
    ]);
    assert_eq!(timing.slowest_lines(), vec![slowest("sqlite", "2.0")]);
}

#[test]
fn a_binary_name_without_a_hash_is_kept_whole() {
    let timing = timing_for(&[
        ("Running tests/a.rs (target/debug/deps/my-tool-name)", 0.0),
        ("test result: ok. 1 passed; finished in 2.00s", 0.0),
    ]);
    assert_eq!(timing.slowest_lines(), vec![slowest("my-tool-name", "2.0")]);
}

#[test]
fn a_sixteen_character_suffix_that_is_not_all_hex_is_kept_whole() {
    let timing = timing_for(&[
        (
            "Running tests/a.rs (target/debug/deps/my-tool-0123456789abcdez)",
            0.0,
        ),
        ("test result: ok. 1 passed; finished in 2.00s", 0.0),
    ]);
    assert_eq!(
        timing.slowest_lines(),
        vec![slowest("my-tool-0123456789abcdez", "2.0")]
    );
}

#[test]
fn a_result_without_a_running_line_or_seconds_is_ignored() {
    let timing = timing_for(&[
        ("test result: ok. 1 passed; finished in 2.00s", 0.0),
        (
            "Running tests/a.rs (target/debug/deps/a-0123456789abcdef)",
            0.0,
        ),
        ("test result: ok. 1 passed; 0 failed", 0.0),
    ]);
    assert!(timing.slowest_lines().is_empty());
}

#[test]
fn interleaved_running_lines_give_the_latest_binary_its_last_result() {
    let timing = timing_for(&[
        (
            "Running tests/a.rs (target/debug/deps/a-0123456789abcdef)",
            0.0,
        ),
        (
            "Running tests/b.rs (target/debug/deps/b-0123456789abcdef)",
            0.0,
        ),
        ("test result: ok. 1 passed; finished in 3.00s", 0.0),
        ("test result: ok. 1 passed; finished in 9.00s", 0.0),
    ]);
    assert_eq!(timing.slowest_lines(), vec![slowest("b", "9.0")]);
}

#[test]
fn the_label_splits_the_total_into_build_and_run() {
    assert_eq!(
        elapsed_label(1104.0, Some(312.4)),
        "1104.0s: build 312.4s, run 791.6s"
    );
    assert_eq!(
        elapsed_label(10.0, Some(12.0)),
        "10.0s: build 10.0s, run 0.0s"
    );
}

#[test]
fn a_timed_step_records_the_split_and_lists_the_slowest_binaries() {
    let mut results = Vec::new();
    run_timed_step(&mut results, "test", None, || Ok(timing_for(RECORDED)));
    assert_eq!(results[0].build_secs, Some(312.4));
    assert_eq!(results[0].detail.len(), 4);
    run_timed_step(&mut results, "test", None, || Err("boom".to_string()));
    assert_eq!(results[1].build_secs, None);
    assert!(results[1].detail.is_empty());
}

fn saved_summary(results: &[StepResult]) -> (String, String) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let git = |args: &[&str]| git_in(root, args);
    git(&["init", "-q"]);
    git(&["commit", "-q", "--allow-empty", "-m", "c"]);
    let head = command_stdout(root, "git", &["rev-parse", "HEAD"]);
    print_summary(Profile::Full, root, &head, "(unavailable)", results);
    (head, saved_text(root))
}

#[test]
fn the_saved_summary_keeps_the_pass_prefix_and_head_line_with_the_split() {
    let (head, text) = saved_summary(&[StepResult {
        name: "test".to_string(),
        outcome: Outcome::Pass,
        elapsed_secs: 1104.0,
        detail: vec![slowest("integration", "700.2")],
        build_secs: Some(312.4),
    }]);
    assert!(text.contains(&format!("\nHEAD  {head}\n")));
    assert!(text.contains(&format!(
        "PASS  test  (1104.0s: build 312.4s, run 791.6s)\n{}\n",
        slowest("integration", "700.2")
    )));
}

#[test]
fn a_blocked_step_prints_its_reason_without_the_build_and_run_split() {
    let (_, text) = saved_summary(&[StepResult {
        name: "other-platform".to_string(),
        outcome: Outcome::Blocked("linker missing".to_string()),
        elapsed_secs: 0.0,
        detail: Vec::new(),
        build_secs: None,
    }]);
    assert!(text.contains("FAIL  other-platform  — linker missing\n"));
    assert!(!text.contains("build "));
}

#[test]
fn time_spent_building_before_the_test_command_counts_as_build_time() {
    let built = timing_for(&[("    Finished `test` profile target(s) in 10.00s", 10.0)]);
    assert_eq!(built.after_prebuild(300.0).build_secs(), Some(310.0));
    let failed = timing_for(&[("error: could not compile `iqleb-core`", 5.0)]);
    assert_eq!(failed.after_prebuild(300.0).build_secs(), None);
}

const SHARED_STEM: &[(&str, &str, &str)] = &[
    ("unittests src/lib.rs", "iqleb_cli", "0.20"),
    ("unittests src/main.rs", "iqleb", "0.10"),
    ("tests/integration.rs", "integration", "141.60"),
    ("unittests src/lib.rs", "iqleb_core", "1.50"),
    ("tests/integration.rs", "integration", "182.20"),
    ("tests/sqlite.rs", "sqlite", "9.00"),
];

#[test]
fn binaries_sharing_a_name_across_packages_are_named_by_their_package() {
    assert_eq!(
        timing_of(SHARED_STEM).slowest_lines(),
        vec![
            slowest("iqleb_core/integration", "182.2"),
            slowest("iqleb_cli/integration", "141.6"),
            slowest("sqlite", "9.0"),
            slowest("iqleb_core", "1.5"),
            slowest("iqleb_cli", "0.2"),
        ]
    );
}

const WORKSPACE_ORDER: &[(&str, &str, &str)] = &[
    ("unittests src/lib.rs", "iqleb_app_lib", "0.30"),
    ("unittests src/main.rs", "iqleb_app", "0.00"),
    ("unittests src/lib.rs", "iqleb_bench", "0.10"),
    ("unittests src/lib.rs", "iqleb_cli", "0.20"),
    ("unittests src/main.rs", "iqleb", "0.10"),
    ("tests/integration.rs", "integration", "141.60"),
    ("unittests src/lib.rs", "iqleb_core", "1.50"),
    ("tests/integration.rs", "integration", "182.20"),
];

#[test]
fn a_package_with_no_test_binaries_does_not_lend_its_name_to_the_next_package() {
    assert_eq!(
        timing_of(WORKSPACE_ORDER).slowest_lines()[..2],
        [
            slowest("iqleb_core/integration", "182.2"),
            slowest("iqleb_cli/integration", "141.6"),
        ]
    );
}

#[test]
fn a_lib_path_with_backslashes_names_the_package() {
    let timing = timing_for(&[
        (
            "Running unittests src\\lib.rs (target\\debug\\deps\\iqleb_app_lib-0123456789abcdef.exe)",
            0.0,
        ),
        ("test result: ok. 1 passed; finished in 0.10s", 0.0),
        (
            "Running unittests src\\lib.rs (target\\debug\\deps\\iqleb_cli-1123456789abcdef.exe)",
            0.0,
        ),
        ("test result: ok. 1 passed; finished in 0.20s", 0.0),
        (
            "Running tests\\integration.rs (target\\debug\\deps\\integration-2123456789abcdef.exe)",
            0.0,
        ),
        ("test result: ok. 1 passed; finished in 5.00s", 0.0),
        (
            "Running unittests src\\lib.rs (target\\debug\\deps\\iqleb_core-3123456789abcdef.exe)",
            0.0,
        ),
        ("test result: ok. 1 passed; finished in 0.30s", 0.0),
        (
            "Running tests\\integration.rs (target\\debug\\deps\\integration-4123456789abcdef.exe)",
            0.0,
        ),
        ("test result: ok. 1 passed; finished in 6.00s", 0.0),
    ]);
    assert_eq!(
        timing.slowest_lines()[..2],
        [
            slowest("iqleb_core/integration", "6.0"),
            slowest("iqleb_cli/integration", "5.0"),
        ]
    );
}

#[test]
fn a_package_with_no_library_is_named_by_its_first_unittests_binary_after_tests() {
    let timing = timing_of(&[
        ("unittests src/lib.rs", "iqleb_image", "0.10"),
        ("tests/integration.rs", "integration", "4.00"),
        ("unittests src/main.rs", "xtask", "0.20"),
        ("tests/integration.rs", "integration", "7.00"),
    ]);
    assert_eq!(
        timing.slowest_lines()[..2],
        [
            slowest("xtask/integration", "7.0"),
            slowest("iqleb_image/integration", "4.0"),
        ]
    );
}
