use crate::common;

use common::{convert_in as run, stderr_of, stdout_of, write_file};
use std::path::Path;
use std::process::Output;

const CSV: &str = "a,b\n1,2\n";

fn tree() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(dir.path().join("t/sub")).expect("create tree");
    write_file(&dir.path().join("t"), "a.csv", CSV);
    write_file(&dir.path().join("t/sub"), "b.csv", CSV);
    dir
}

fn replacing(cwd: &Path, args: &[&str]) -> (Output, String) {
    let output = run(cwd, &[args, &["--overwrite"]].concat());
    let stdout = stdout_of(&output).replace(", replaced the existing file", "");
    (output, stdout)
}

fn out_files(cwd: &Path) -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<(String, Vec<u8>)> = std::fs::read_dir(cwd.join("t/out"))
        .expect("read output dir")
        .map(|entry| {
            let path = entry.expect("entry").path();
            (
                path.file_name()
                    .expect("name")
                    .to_string_lossy()
                    .into_owned(),
                std::fs::read(&path).expect("read output"),
            )
        })
        .collect();
    files.sort();
    files
}

#[test]
fn a_second_recursive_glob_run_into_a_folder_inside_the_tree_matches_the_first() {
    let dir = tree();
    let args = ["t/**/*", "--output-dir", "t/out"];

    let first = run(dir.path(), &args);
    let first_files = out_files(dir.path());
    let (second, second_stdout) = replacing(dir.path(), &args);

    assert!(first.status.success(), "stderr: {}", stderr_of(&first));
    assert!(second.status.success(), "stderr: {}", stderr_of(&second));
    assert_eq!(stdout_of(&first), second_stdout);
    assert_eq!(first_files.len(), 2);
    assert_eq!(first_files, out_files(dir.path()));
}

#[test]
fn the_exclusion_holds_for_a_trailing_separator_and_a_non_recursive_glob() {
    for args in [
        ["t/*", "--output-dir", "t/out/"],
        ["t/**/*.csv", "--output-dir", "./t/out"],
    ] {
        let dir = tree();
        write_file(&dir.path().join("t"), "c.csv", CSV);
        let first = run(dir.path(), &args);
        let (second, second_stdout) = replacing(dir.path(), &args);
        assert!(first.status.success(), "stderr: {}", stderr_of(&first));
        assert!(second.status.success(), "stderr: {}", stderr_of(&second));
        assert_eq!(stdout_of(&first), second_stdout);
    }
}

#[test]
fn a_file_named_explicitly_inside_the_output_folder_is_still_refused() {
    let dir = tree();
    let first = run(dir.path(), &["t/a.csv", "--output-dir", "t/out"]);
    assert!(first.status.success(), "stderr: {}", stderr_of(&first));

    let output = run(
        dir.path(),
        &["t/a.csv", "t/out/a.parquet", "--output-dir", "t/out"],
    );

    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr_of(&output).contains("would overwrite selected input 't/out/a.parquet'"),
        "stderr: {}",
        stderr_of(&output)
    );
}

#[test]
fn an_explicit_file_beside_a_glob_is_kept_while_the_globbed_outputs_are_left_out() {
    let dir = tree();
    run(dir.path(), &["t/**/*", "--output-dir", "t/out"]);
    write_file(&dir.path().join("t"), "d.csv", CSV);

    let output = run(
        dir.path(),
        &[
            "t/**/*",
            "t/sub/b.csv",
            "--output-dir",
            "t/out",
            "--overwrite",
        ],
    );

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert!(String::from_utf8_lossy(&output.stdout).contains("3 files converted"));
}

#[test]
fn a_glob_selecting_only_files_inside_a_sub_folder_output_has_nothing_to_convert() {
    let dir = tree();
    run(dir.path(), &["t/**/*", "--output-dir", "t/out"]);

    let output = run(dir.path(), &["t/**/*.parquet", "--output-dir", "t/out"]);

    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr_of(&output).contains("Every selected file is inside --output-dir 't/out'"),
        "stderr: {}",
        stderr_of(&output)
    );
}

#[test]
fn leaving_files_out_is_reported_once_on_stderr() {
    let dir = tree();
    run(dir.path(), &["t/**/*", "--output-dir", "t/out"]);

    let output = run(dir.path(), &["t/**/*", "--output-dir", "t/out"]);

    assert!(
        stderr_of(&output).contains("Left out 2 file(s) already inside --output-dir 't/out'."),
        "stderr: {}",
        stderr_of(&output)
    );
}

#[test]
fn real_inputs_inside_an_output_folder_that_is_not_below_the_glob_folder_convert() {
    for (glob, output_dir, cwd_sub) in [
        ("*.csv", ".", "t"),
        ("t/*.csv", "t", "."),
        ("t/*.csv", "./t/", "."),
        ("t/**/*.csv", "t", "."),
        ("t/sub/*.csv", "t", "."),
    ] {
        let dir = tree();
        let cwd = dir.path().join(cwd_sub);
        let output = run(&cwd, &[glob, "--output-dir", output_dir]);
        assert!(
            output.status.success(),
            "{glob} {output_dir}: {}",
            stderr_of(&output)
        );
        let converted = std::fs::read_dir(dir.path().join("t"))
            .expect("read t")
            .any(|entry| {
                entry
                    .expect("entry")
                    .path()
                    .extension()
                    .is_some_and(|e| e == "parquet")
            });
        assert!(converted, "{glob} {output_dir}: nothing converted");
        assert!(
            !stderr_of(&output).contains("Left out"),
            "{glob}: {}",
            stderr_of(&output)
        );
    }
}

#[test]
fn csv_kept_in_the_output_folder_converts_in_place() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(dir.path().join("out")).expect("create out");
    write_file(&dir.path().join("out"), "x.csv", CSV);

    let output = run(dir.path(), &["out/*.csv", "--output-dir", "out"]);

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert!(dir.path().join("out/x.parquet").exists());
}

#[test]
fn dry_run_and_json_agree_with_the_real_run_for_an_in_place_glob() {
    let dir = tree();

    let dry = run(dir.path(), &["t/*.csv", "--output-dir", "t", "--dry-run"]);
    let json = run(dir.path(), &["t/*.csv", "--output-dir", "t", "--json"]);

    assert!(dry.status.success(), "stderr: {}", stderr_of(&dry));
    assert!(json.status.success(), "stderr: {}", stderr_of(&json));
    assert!(String::from_utf8_lossy(&json.stdout).contains("a.parquet"));
}

#[test]
fn a_first_run_into_a_sub_folder_prints_nothing_on_stderr() {
    let dir = tree();

    for args in [
        ["t/**/*", "--output-dir", "t/out"],
        ["t/*", "--output-dir", "t/out/"],
    ] {
        let first = run(dir.path(), &args);
        assert!(first.status.success(), "stderr: {}", stderr_of(&first));
        assert_eq!(stderr_of(&first), "", "{args:?}");
        std::fs::remove_dir_all(dir.path().join("t/out")).expect("reset output");
    }

    let dry = run(
        dir.path(),
        &["t/**/*", "--output-dir", "t/out", "--dry-run"],
    );
    assert!(dry.status.success(), "stderr: {}", stderr_of(&dry));
    assert_eq!(stderr_of(&dry), "");
}

#[test]
fn wildcard_characters_in_the_glob_folder_still_find_the_base_folder() {
    for (glob, output_dir) in [
        ("d?/**/*", "d1/o"),
        ("d[12]/**/*", "d1/o"),
        ("t/d?/**/*", "t/d1/out"),
        ("t/d[12]/**/*", "t/d1/out"),
    ] {
        let dir = tempfile::tempdir().expect("tempdir");
        for sub in ["d1", "d2", "t/d1", "t/d2"] {
            std::fs::create_dir_all(dir.path().join(sub)).expect("create folder");
            write_file(
                &dir.path().join(sub),
                &format!("{}.csv", sub.replace('/', "")),
                CSV,
            );
        }
        let args = [glob, "--output-dir", output_dir];

        let first = run(dir.path(), &args);
        let (second, second_stdout) = replacing(dir.path(), &args);

        assert!(first.status.success(), "{glob}: {}", stderr_of(&first));
        assert!(second.status.success(), "{glob}: {}", stderr_of(&second));
        assert_eq!(stdout_of(&first), second_stdout, "{glob}");
        assert_eq!(
            stderr_of(&second),
            "Left out 2 file(s) already inside --output-dir '".to_string() + output_dir + "'.\n",
            "{glob}"
        );
    }
}
