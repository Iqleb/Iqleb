use crate::common::{run_in as run, stderr_of, stdout_of, write_file};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Output;

const CSV: &str = "id,name\n1,Amina\n2,Omar\n";

const TO_JSON_REFUSALS: [&[&str]; 8] = [
    &["--to", "json", "--codec", "zstd"],
    &["--to", "json", "--row-group-size", "2048"],
    &["--to", "json", "--output-no-header"],
    &["--to", "json", "--line-ending", "crlf"],
    &["--to", "json", "--output-delimiter", ";"],
    &["--to", "csv", "--output-delimiter", ";"],
    &["--page-size", "a4"],
    &["--margin", "5"],
];

fn summary_of(output: &Output) -> Value {
    serde_json::from_str(&stdout_of(output)).expect("json summary on stdout")
}

fn parquet_seed(dir: &Path) -> PathBuf {
    write_file(dir, "seed.csv", CSV);
    let output = run(dir, &["convert", "seed.csv", "-o", "one.parquet"]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    dir.join("one.parquet")
}

#[test]
fn a_refused_option_prints_a_failed_summary_for_a_single_input() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_file(dir.path(), "a.csv", CSV);
    for flags in TO_JSON_REFUSALS {
        let text = run(dir.path(), &[&["convert", "a.csv"], flags].concat());
        let json = run(
            dir.path(),
            &[&["convert", "a.csv"], flags, &["--json"]].concat(),
        );
        assert_eq!(json.status.code(), Some(1), "{flags:?}");
        assert_eq!(text.status.code(), Some(1), "{flags:?}");
        let summary = summary_of(&json);
        assert_eq!(summary["total"], 1, "{flags:?}");
        assert_eq!(summary["failed"], 1, "{flags:?}");
        assert_eq!(summary["results"][0]["input"], "a.csv", "{flags:?}");
        assert_eq!(summary["results"][0]["status"], "failed", "{flags:?}");
        assert_eq!(
            summary["results"][0]["error"].as_str().unwrap(),
            stderr_of(&text).trim_end(),
            "{flags:?}"
        );
        assert_eq!(
            stderr_of(&json).trim_end(),
            "1 of 1 conversions failed.",
            "{flags:?}"
        );
        assert!(!dir.path().join("a.json").exists());
    }
}

#[test]
fn a_refused_output_delimiter_keeps_the_error_kind_of_the_default_target_form() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_file(dir.path(), "a.csv", CSV);
    let typed = summary_of(&run(
        dir.path(),
        &[
            "convert",
            "a.csv",
            "--to",
            "json",
            "--output-delimiter",
            ";",
            "--json",
        ],
    ));
    let default = summary_of(&run(
        dir.path(),
        &["convert", "a.csv", "--output-delimiter", ";", "--json"],
    ));
    assert_eq!(
        typed["results"][0]["errorKind"],
        default["results"][0]["errorKind"]
    );
    assert_eq!(
        typed["results"][0]["errorKind"],
        "unsupported-output-delimiter"
    );
    assert_eq!(typed["results"][0]["errorFields"]["to"], "JSON");
}

#[test]
fn a_refused_from_prints_a_failed_summary() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_file(dir.path(), "a.csv", CSV);
    let output = run(dir.path(), &["convert", "a.csv", "--from", "csv", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    let summary = summary_of(&output);
    assert_eq!(summary["failed"], 1);
    assert_eq!(
        summary["results"][0]["error"],
        "--from only applies when reading from stdin ('-')."
    );
}

#[test]
fn a_refused_option_prints_one_failed_entry_per_input_of_a_batch() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_file(dir.path(), "a.csv", CSV);
    write_file(dir.path(), "c.csv", CSV);
    let output = run(
        dir.path(),
        &[
            "convert", "a.csv", "c.csv", "--to", "json", "--codec", "zstd", "--json",
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    let summary = summary_of(&output);
    assert_eq!(summary["total"], 2);
    assert_eq!(summary["failed"], 2);
    assert_eq!(stderr_of(&output).trim_end(), "2 of 2 conversions failed.");
}

#[test]
fn a_refused_option_keeps_its_text_output() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_file(dir.path(), "a.csv", CSV);
    let output = run(
        dir.path(),
        &["convert", "a.csv", "--to", "json", "--codec", "zstd"],
    );
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout_of(&output), "");
    assert_eq!(
        stderr_of(&output),
        "--codec only applies to Parquet output, not JSON.\n"
    );
}

#[test]
fn a_missing_input_without_a_known_extension_is_reported_as_missing() {
    let dir = tempfile::tempdir().expect("tempdir");
    for name in ["data", "data.cvs", "no/such/data", "~/data"] {
        let not_found = std::fs::metadata(dir.path().join(name)).unwrap_err();
        assert_eq!(not_found.kind(), std::io::ErrorKind::NotFound, "{name}");
        let expected = format!("Could not read '{name}': {not_found}");
        for args in [
            vec!["convert", name],
            vec!["convert", name, "--dry-run"],
            vec!["inspect", name],
        ] {
            let output = run(dir.path(), &args);
            assert_eq!(output.status.code(), Some(1), "{args:?}");
            assert!(
                stderr_of(&output).contains(&expected) || stdout_of(&output).contains(&expected),
                "{args:?}: {} {}",
                stdout_of(&output),
                stderr_of(&output)
            );
        }
        let output = run(dir.path(), &["convert", name, "--json"]);
        let summary = summary_of(&output);
        assert_eq!(summary["results"][0]["errorKind"], "io", "{name}");
        assert!(summary["results"][0]["error"]
            .as_str()
            .unwrap()
            .starts_with(&expected));
    }
}

#[test]
fn an_existing_input_without_a_known_extension_keeps_the_extension_message() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_file(dir.path(), "data", CSV);
    for args in [vec!["convert", "data"], vec!["inspect", "data"]] {
        let output = run(dir.path(), &args);
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        assert!(
            stderr_of(&output).starts_with("'data' has an unrecognized extension. Iqleb reads"),
            "{args:?}: {}",
            stderr_of(&output)
        );
    }
}

#[cfg(unix)]
#[test]
fn a_missing_input_through_a_broken_link_is_reported_as_missing() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::os::unix::fs::symlink("gone", dir.path().join("link")).expect("symlink");
    let output = run(dir.path(), &["convert", "link"]);
    assert!(
        stderr_of(&output).starts_with("Could not read 'link': No such file or directory"),
        "{}",
        stderr_of(&output)
    );
}

#[test]
fn a_directory_without_a_known_extension_keeps_its_directory_message() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir(dir.path().join("folder")).expect("mkdir");
    let output = run(dir.path(), &["convert", "folder"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr_of(&output).contains("is a directory"),
        "{}",
        stderr_of(&output)
    );
}

const INFERRED_REFUSALS: [(&str, &[&str], &str); 8] = [
    (
        "y.json",
        &["--line-ending", "crlf"],
        "--line-ending only applies to CSV, TSV, PSV and delimited text output, not JSON.",
    ),
    (
        "y.json",
        &["--row-group-size", "2048"],
        "--row-group-size only applies to Parquet output, not JSON.",
    ),
    (
        "y.json",
        &["--codec", "zstd"],
        "--codec only applies to Parquet output, not JSON.",
    ),
    (
        "y.json",
        &["--output-no-header"],
        "--output-no-header only applies to CSV, TSV, PSV and delimited text output, not JSON.",
    ),
    (
        "y.csv",
        &["--codec", "zstd"],
        "--codec only applies to Parquet output, not CSV.",
    ),
    (
        "y.csv",
        &["--row-group-size", "2048"],
        "--row-group-size only applies to Parquet output, not CSV.",
    ),
    (
        "y.xlsx",
        &["--output-no-header"],
        "--output-no-header only applies to CSV, TSV, PSV and delimited text output, not XLSX.",
    ),
    (
        "y.xlsx",
        &["--line-ending", "crlf"],
        "--line-ending only applies to CSV, TSV, PSV and delimited text output, not XLSX.",
    ),
];

#[test]
fn an_inferred_output_target_refuses_flags_it_cannot_use() {
    let dir = tempfile::tempdir().expect("tempdir");
    let seed = parquet_seed(dir.path());
    for (name, flags, message) in INFERRED_REFUSALS {
        let args = [&["convert", seed.to_str().unwrap(), "-o", name], flags].concat();
        let output = run(dir.path(), &args);
        assert_eq!(output.status.code(), Some(1), "{name} {flags:?}");
        assert_eq!(stderr_of(&output).trim_end(), message, "{name} {flags:?}");
        assert!(!dir.path().join(name).exists(), "{name} {flags:?} wrote");

        let json = run(dir.path(), &[args.as_slice(), &["--json"]].concat());
        assert_eq!(json.status.code(), Some(1), "{name} {flags:?}");
        let summary = summary_of(&json);
        assert_eq!(summary["results"][0]["error"], message, "{name} {flags:?}");
        assert!(!dir.path().join(name).exists(), "{name} {flags:?} wrote");
    }
}

#[test]
fn an_inferred_compressed_output_target_refuses_like_its_inner_format() {
    let dir = tempfile::tempdir().expect("tempdir");
    let seed = parquet_seed(dir.path());
    let output = run(
        dir.path(),
        &[
            "convert",
            seed.to_str().unwrap(),
            "-o",
            "y.json.gz",
            "--line-ending",
            "crlf",
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr_of(&output).contains("not JSON."),
        "{}",
        stderr_of(&output)
    );
}

#[test]
fn an_inferred_parquet_output_target_still_accepts_codec_and_row_group_size() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_file(dir.path(), "a.csv", CSV);
    let output = run(
        dir.path(),
        &[
            "convert",
            "a.csv",
            "-o",
            "y.parquet",
            "--codec",
            "zstd",
            "--row-group-size",
            "1024",
        ],
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(dir.path().join("y.parquet").exists());
}

#[test]
fn an_unnamed_or_unrecognised_output_target_does_not_refuse_the_flags() {
    let dir = tempfile::tempdir().expect("tempdir");
    let seed = parquet_seed(dir.path());
    let output = run(
        dir.path(),
        &[
            "convert",
            seed.to_str().unwrap(),
            "-o",
            "-",
            "--line-ending",
            "crlf",
        ],
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    let output = run(
        dir.path(),
        &[
            "convert",
            seed.to_str().unwrap(),
            "-o",
            "y.unknown",
            "--codec",
            "zstd",
        ],
    );
    assert!(
        !stderr_of(&output).contains("only applies to Parquet"),
        "{}",
        stderr_of(&output)
    );
}

#[test]
fn a_default_target_still_ignores_flags_it_cannot_use() {
    let dir = tempfile::tempdir().expect("tempdir");
    let seed = parquet_seed(dir.path());
    let output = run(
        dir.path(),
        &[
            "convert",
            seed.to_str().unwrap(),
            "--line-ending",
            "crlf",
            "--output-no-header",
        ],
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
}

#[test]
fn a_refusal_for_piped_output_or_a_dry_run_prints_no_summary() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_file(dir.path(), "a.csv", CSV);
    for args in [
        vec![
            "convert", "a.csv", "--to", "json", "--codec", "zstd", "-o", "-", "--json",
        ],
        vec![
            "convert",
            "a.csv",
            "--to",
            "json",
            "--codec",
            "zstd",
            "--dry-run",
            "--json",
        ],
        vec![
            "convert",
            "a.csv",
            "--page-size",
            "a4",
            "--dry-run",
            "--json",
        ],
        vec!["convert", "a.csv", "--from", "csv", "--dry-run", "--json"],
        vec![
            "convert", "-", "--from", "csv", "--to", "json", "--codec", "zstd", "--json",
        ],
    ] {
        let output = run(dir.path(), &args);
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        assert_eq!(stdout_of(&output), "", "{args:?}");
        assert!(
            !stderr_of(&output).contains("conversions failed"),
            "{args:?}: {}",
            stderr_of(&output)
        );
    }
}
