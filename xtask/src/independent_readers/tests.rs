use std::ffi::OsString;

use super::*;

fn output_of(
    directory: &Path,
    success: bool,
    passed: usize,
) -> (Result<(), String>, String, Vec<Vec<String>>) {
    let mut out = Vec::new();
    let mut calls = Vec::new();
    let mut cargo = |args: &[String]| {
        calls.push(args.to_vec());
        Ok(CargoRun { success, passed })
    };
    let result = execute(&path_of(directory), &mut out, &mut cargo);
    (result, String::from_utf8(out).unwrap(), calls)
}

fn path_of(directory: &std::path::Path) -> OsString {
    std::env::join_paths([directory]).unwrap()
}

#[cfg(unix)]
fn fake_tool(directory: &std::path::Path, name: &str, version: &str) {
    crate::exec_ready::write_executable(
        &directory.join(name),
        &format!("#!/bin/sh\necho '{version}'\n"),
    );
}

#[test]
fn no_tool_on_path_prints_skip_lines_and_a_final_skipped_line_without_running() {
    let empty = tempfile::tempdir().unwrap();
    let (result, output, calls) = output_of(empty.path(), true, 1);
    assert_eq!(result, Ok(()));
    assert!(calls.is_empty());
    let lines: Vec<&str> = output.lines().collect();
    assert_eq!(lines[0], "SKIP soffice: not installed");
    assert_eq!(lines[1], "SKIP pandoc: not installed");
    assert_eq!(lines[2], "SKIP epubcheck: not installed");
    assert_eq!(lines[3], "SKIP pillow: not installed");
    assert_eq!(lines[4], "SKIP pdftoppm: not installed");
    assert!(
        lines[5].starts_with("SKIPPED independent readers"),
        "{output}"
    );
    assert!(!output.contains("PASS"), "{output}");
}

#[cfg(unix)]
#[test]
fn found_tools_print_their_version_and_run_only_their_tests() {
    let directory = tempfile::tempdir().unwrap();
    fake_tool(directory.path(), "pandoc", "pandoc 9.9");
    let (result, output, calls) = output_of(directory.path(), true, 4);
    assert_eq!(result, Ok(()));
    let lines: Vec<&str> = output.lines().collect();
    assert_eq!(lines[0], "SKIP soffice: not installed");
    assert_eq!(lines[1], "FOUND pandoc pandoc 9.9", "{output}");
    assert_eq!(
        lines[5],
        "PASSED independent readers: 4 test(s) with pandoc \
         (soffice, epubcheck, pillow, pdftoppm SKIPPED)"
    );
    assert_eq!(calls.len(), 1);
    assert!(calls[0].ends_with(&["--ignored".to_owned(), "pandoc_".to_owned()]));
}

#[cfg(unix)]
#[test]
fn both_tools_found_run_both_filters_and_report_a_plain_pass() {
    let directory = tempfile::tempdir().unwrap();
    fake_tool(directory.path(), "soffice", "LibreOffice 1.2");
    fake_tool(directory.path(), "pandoc", "pandoc 3.4");
    let (result, output, calls) = output_of(directory.path(), true, 9);
    assert_eq!(result, Ok(()));
    assert!(
        output.starts_with("FOUND soffice LibreOffice 1.2\nFOUND pandoc pandoc 3.4\n"),
        "{output}"
    );
    assert!(
        output.ends_with(
            "PASSED independent readers: 9 test(s) with soffice, pandoc \
             (epubcheck, pillow, pdftoppm SKIPPED)\n"
        ),
        "{output}"
    );
    assert!(calls[0].ends_with(&[
        "--ignored".to_owned(),
        "soffice_".to_owned(),
        "pandoc_".to_owned()
    ]));
}

#[cfg(unix)]
#[test]
fn a_failing_check_fails_the_command_without_a_passed_line() {
    let directory = tempfile::tempdir().unwrap();
    fake_tool(directory.path(), "pandoc", "pandoc 3.4");
    let (result, output, _) = output_of(directory.path(), false, 2);
    assert!(result.unwrap_err().contains("check failed"));
    assert!(!output.contains("PASSED"), "{output}");
}

#[cfg(unix)]
#[test]
fn a_run_that_executed_no_test_is_an_error_not_a_pass() {
    let directory = tempfile::tempdir().unwrap();
    fake_tool(directory.path(), "pandoc", "pandoc 3.4");
    let (result, output, _) = output_of(directory.path(), true, 0);
    assert!(result
        .unwrap_err()
        .contains("no independent-reader test ran"));
    assert!(!output.contains("PASSED"), "{output}");
}

#[test]
fn the_preflight_skip_reason_names_the_missing_tools_only_when_both_are_absent() {
    let empty = tempfile::tempdir().unwrap();
    let reason = missing_reason(&path_of(empty.path())).expect("skip");
    assert!(reason.starts_with("not installed"), "{reason}");
    for tool in ["soffice", "pandoc", "epubcheck", "pillow", "pdftoppm"] {
        assert!(reason.contains(tool), "{reason}");
    }
}

#[cfg(unix)]
#[test]
fn the_preflight_runs_when_one_tool_is_installed() {
    for tool in ["soffice", "pdftoppm"] {
        let directory = tempfile::tempdir().unwrap();
        fake_tool(directory.path(), tool, "1.2");
        assert_eq!(missing_reason(&path_of(directory.path())), None, "{tool}");
    }
}

#[test]
fn passed_tests_are_counted_across_every_result_line() {
    let output = "running 3 tests\ntest result: ok. 3 passed; 0 failed; 1 ignored\n\
                  test result: ok. 0 passed; 0 failed; 0 ignored\n\
                  test result: FAILED. 5 passed; 1 failed\n";
    assert_eq!(passed_count(output), 3);
}

#[test]
fn arguments_are_refused() {
    assert!(run(&["--all".to_owned()])
        .unwrap_err()
        .contains("unknown argument"));
}

#[test]
fn cargo_args_select_the_ignored_tests_of_the_found_tools() {
    let args = cargo_args("independent_readers", &["soffice"]);
    assert_eq!(&args[..3], ["test", "-p", "iqleb-core"]);
    assert!(args.contains(&"--locked".to_owned()));
    assert_eq!(&args[args.len() - 2..], ["--ignored", "soffice_"]);
}

#[cfg(unix)]
#[test]
fn pdftoppm_runs_the_media_binary_with_its_own_prefix_filter() {
    let directory = tempfile::tempdir().unwrap();
    fake_tool(directory.path(), "pdftoppm", "pdftoppm version 24.02.0");
    let (result, output, calls) = output_of(directory.path(), true, 1);
    assert_eq!(result, Ok(()));
    assert!(
        output.contains("FOUND pdftoppm pdftoppm version 24.02.0\n"),
        "{output}"
    );
    assert!(output.ends_with(
        "PASSED independent readers: 1 test(s) with pdftoppm \
         (soffice, pandoc, epubcheck, pillow SKIPPED)\n"
    ));
    assert_eq!(calls.len(), 1);
    assert!(calls[0].contains(&"integration_media".to_owned()));
    assert!(calls[0].ends_with(&["--ignored".to_owned(), "pdftoppm_".to_owned()]));
}

#[cfg(unix)]
#[test]
fn tools_with_different_targets_run_once_per_target() {
    let directory = tempfile::tempdir().unwrap();
    fake_tool(directory.path(), "pandoc", "pandoc 3.4");
    fake_tool(directory.path(), "pdftoppm", "pdftoppm 24");
    let (result, _, calls) = output_of(directory.path(), true, 2);
    assert_eq!(result, Ok(()));
    assert_eq!(calls.len(), 2);
    assert!(calls[0].contains(&"independent_readers".to_owned()));
    assert!(calls[1].contains(&"integration_media".to_owned()));
}

#[cfg(unix)]
#[test]
fn python_without_pillow_is_a_skip_and_python_with_it_runs_the_pillow_tests() {
    let directory = tempfile::tempdir().unwrap();
    let python = directory.path().join("python3");
    crate::exec_ready::write_executable(
        &python,
        "#!/bin/sh\necho 'line 1: no module named PIL' >&2\nexit 1\n",
    );
    let (_, output, calls) = output_of(directory.path(), true, 1);
    assert!(output.contains("SKIP pillow: not installed\n"), "{output}");
    assert!(calls.is_empty());
    fake_tool(directory.path(), "python3", "Pillow 12.0");
    let (_, output, calls) = output_of(directory.path(), true, 1);
    assert!(output.contains("FOUND pillow Pillow 12.0\n"), "{output}");
    assert!(calls[0].ends_with(&["--ignored".to_owned(), "pillow_".to_owned()]));
}

#[cfg(unix)]
#[test]
fn the_version_is_the_first_line_with_a_number() {
    let directory = tempfile::tempdir().unwrap();
    crate::exec_ready::write_executable(
        &directory.path().join("epubcheck"),
        "#!/bin/sh\necho 'usage: epubcheck [path]'\necho\necho 'EpubCheck v5.4.0'\n",
    );
    crate::exec_ready::write_executable(
        &directory.path().join("pdftoppm"),
        "#!/bin/sh\necho 'pdftoppm version 24.02.0' >&2\nexit 99\n",
    );
    let found = detect(&path_of(directory.path()));
    assert_eq!(found[2].version.as_deref(), Some("EpubCheck v5.4.0"));
    assert_eq!(
        found[4].version.as_deref(),
        Some("pdftoppm version 24.02.0")
    );
}

#[cfg(unix)]
#[test]
fn a_version_command_that_does_not_end_is_stopped() {
    let tool = Tool {
        name: "sh",
        program: "sh",
        version: &["-c", "sleep 30 & echo v1"],
        target: "",
    };
    let version = version_of(&tool, Path::new("sh"), Duration::from_millis(200));
    assert_eq!(version.as_deref(), Some(UNKNOWN_VERSION));
}
