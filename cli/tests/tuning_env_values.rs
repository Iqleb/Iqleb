use crate::common::{iqleb, stderr_of, write_file};
use std::path::Path;

const MEMORY: (&str, &str) = (
    "IQLEB_MEMORY_BUDGET_MB",
    "a whole number of MiB greater than zero",
);
const CPU: (&str, &str) = ("IQLEB_CPU_BUDGET", "a whole number greater than zero");
const PARQUET_JOBS: (&str, &str) = ("IQLEB_PARQUET_JOBS", "a whole number");
const TEXT_JOBS: (&str, &str) = ("IQLEB_TEXT_PARALLEL_JOBS", "a whole number");
const STDIN_BYTES: (&str, &str) = (
    "IQLEB_STDIN_STAGE_MAX_BYTES",
    "a whole number of bytes greater than zero",
);

fn run(dir: &Path, args: &[&str], variable: &str, value: &str) -> (Option<i32>, String, Vec<u8>) {
    let output = iqleb()
        .current_dir(dir)
        .args(args)
        .env(variable, value)
        .output()
        .expect("run iqleb");
    let first = stderr_of(&output)
        .lines()
        .next()
        .unwrap_or_default()
        .to_string();
    (output.status.code(), first, output.stdout)
}

fn refusal(variable: &str, form: &str, value: &str) -> String {
    format!("error: {variable} must be {form} (got '{value}').")
}

#[test]
fn invalid_tuning_values_are_refused_before_anything_converts() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "data.csv", "a,b\n1,2\n");
    let cases: &[((&str, &str), &[&str])] = &[
        (
            MEMORY,
            &[
                "300MB",
                "2G",
                "3e2",
                "-300",
                "0",
                " 0 ",
                "1.5",
                "+x",
                "99999999999999999999",
                "18446744073709551615",
            ],
        ),
        (
            CPU,
            &["2cpus", "3e2", "-1", "0", "1.0", "99999999999999999999"],
        ),
        (
            PARQUET_JOBS,
            &["two", "-1", "1.5", "4x", "99999999999999999999"],
        ),
        (
            TEXT_JOBS,
            &["two", "-1", "1.5", "4x", "99999999999999999999"],
        ),
        (STDIN_BYTES, &["10MB", "-5", "0", " 10", "1e3"]),
    ];
    let commands: &[&[&str]] = &[
        &[
            "convert",
            "data.csv",
            "--to",
            "parquet",
            "-o",
            "out.parquet",
        ],
        &["inspect", "data.csv"],
    ];
    for ((variable, form), values) in cases {
        for value in *values {
            for args in commands {
                let (code, first, stdout) = run(dir.path(), args, variable, value);
                assert_eq!(
                    (code, first.as_str()),
                    (Some(2), refusal(variable, form, value).as_str()),
                    "{variable}={value:?} {args:?}"
                );
                assert!(stdout.is_empty(), "{variable}={value:?} {args:?}");
                assert!(
                    !dir.path().join("out.parquet").exists(),
                    "{variable}={value:?}"
                );
            }
        }
    }
}

#[test]
fn valid_unset_and_empty_tuning_values_still_convert() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "data.csv", "a,b\n1,2\n");
    let cases: &[(&str, &[&str])] = &[
        (MEMORY.0, &["", "300", " 300 ", "2048", "4194304"]),
        (CPU.0, &["", "1", " 2 ", "512"]),
        (PARQUET_JOBS.0, &["", "0", "1", " 2 ", "9999"]),
        (TEXT_JOBS.0, &["", "0", "1", " 2 ", "9999"]),
        (STDIN_BYTES.0, &["", "1", "1048576"]),
    ];
    for (variable, values) in cases {
        for value in *values {
            for args in [
                &[
                    "convert",
                    "data.csv",
                    "--to",
                    "parquet",
                    "-o",
                    "out.parquet",
                    "--overwrite",
                ][..],
                &["inspect", "data.csv"][..],
            ] {
                let (code, first, _) = run(dir.path(), args, variable, value);
                assert_eq!(
                    (code, first.as_str()),
                    (Some(0), ""),
                    "{variable}={value:?} {args:?}"
                );
            }
        }
    }
}

#[test]
fn other_subcommands_and_help_ignore_the_tuning_variables() {
    let dir = tempfile::tempdir().unwrap();
    for args in [&["--help"][..], &["--version"][..], &["formats"][..]] {
        let (code, _, _) = run(dir.path(), args, MEMORY.0, "300MB");
        assert_eq!(code, Some(0), "{args:?}");
    }
}
