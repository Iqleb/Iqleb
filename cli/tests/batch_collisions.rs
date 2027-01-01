use crate::common;

use crate::batch_support::CSV;
use common::{
    iqleb, merges_case, outputs_named, run_on_last, run_on_two, stderr_of, stdout_of, write_file,
};

#[test]
fn selected_inputs_survive_destination_conflicts() {
    for jobs in ["1", "4"] {
        for explicit_target in [false, true] {
            for reverse in [false, true] {
                let dir = tempfile::tempdir().unwrap();
                let source = write_file(dir.path(), "data.csv", "value\n111\n");
                let seed = write_file(dir.path(), "seed.csv", "value\n999\n");
                let victim = dir.path().join("data.parquet");
                let made = run_on_last(&["convert"], &seed, &["-o"], &victim);
                assert!(made.status.success(), "{}", stderr_of(&made));
                let sibling = write_file(dir.path(), "sibling.csv", CSV);
                let before = std::fs::read(&victim).unwrap();
                let mut command = iqleb();
                command.args(["convert", "--jobs", jobs, "--json"]);
                if explicit_target {
                    command.args(["--to", "parquet"]);
                }
                command.arg(&sibling);
                if reverse {
                    command.args([&victim, &source]);
                } else {
                    command.args([&source, &victim]);
                }
                let result = command.output().unwrap();
                assert_eq!(std::fs::read(&source).unwrap(), b"value\n111\n");
                assert_eq!(std::fs::read(&victim).unwrap(), before);
                assert_eq!(std::fs::read(&sibling).unwrap(), CSV.as_bytes());
                assert!(!dir.path().join("sibling.parquet").exists());
                assert!(!result.status.success());
                assert!(result.stdout.is_empty(), "{}", stdout_of(&result));
                assert!(
                    stderr_of(&result).contains("would overwrite selected input"),
                    "{}",
                    stderr_of(&result)
                );
            }
        }
    }
}

#[test]
fn selected_inputs_in_output_directory_follow_filesystem_identity() {
    for jobs in ["1", "4"] {
        for case_variant in [false, true] {
            for skip_existing in [false, true] {
                let dir = tempfile::tempdir().unwrap();
                let out = dir.path().join("out");
                let nested = out.join("sub");
                std::fs::create_dir_all(&nested).unwrap();
                let merges = merges_case(&out);
                let source = write_file(dir.path(), "data.csv", "value\n111\n");
                let name = if case_variant {
                    "DATA.parquet"
                } else {
                    "data.parquet"
                };
                let victim = write_file(&out, name, b"victim");
                let sibling = write_file(dir.path(), "sibling.csv", CSV);
                let mut command = iqleb();
                command
                    .args(["convert", "--to", "parquet", "--jobs", jobs, "--json"])
                    .args([&sibling, &source, &victim])
                    .arg("--output-dir")
                    .arg(nested.join(".."));
                if skip_existing {
                    command.arg("--skip-existing");
                }
                let result = command.output().unwrap();
                assert_eq!(std::fs::read(&source).unwrap(), b"value\n111\n");
                assert_eq!(std::fs::read(&victim).unwrap(), b"victim");
                assert_eq!(std::fs::read(&sibling).unwrap(), CSV.as_bytes());
                let (producer, destination) = if !case_variant || merges {
                    (&source, nested.join("..").join("data.parquet"))
                } else {
                    (&victim, nested.join("..").join(name))
                };
                assert!(!result.status.success());
                assert!(result.stdout.is_empty(), "{}", stdout_of(&result));
                let expected = format!(
                    "'{}' would write '{}' and would overwrite selected input '{}'. Choose a different output directory.",
                    producer.display(),
                    destination.display(),
                    victim.display()
                );
                assert!(
                    stderr_of(&result).contains(&expected),
                    "{}",
                    stderr_of(&result)
                );
                assert_eq!(outputs_named(&out, "parquet"), [name]);
            }
        }
    }
}

#[test]
fn rejects_output_flag_with_multiple_inputs() {
    let dir = tempfile::tempdir().expect("tempdir");
    let a = write_file(dir.path(), "a.csv", CSV);
    let b = write_file(dir.path(), "b.csv", CSV);

    let output = iqleb()
        .arg("convert")
        .args([&a, &b])
        .arg("-o")
        .arg(dir.path().join("out.parquet"))
        .output()
        .expect("run iqleb");

    assert!(!output.status.success());
    assert!(stderr_of(&output).contains("-o/--output"));
    assert!(
        !dir.path().join("out.parquet").exists(),
        "nothing was written"
    );
}

#[test]
fn rejects_two_inputs_writing_the_same_output() {
    let dir = tempfile::tempdir().expect("tempdir");
    let a = write_file(dir.path(), "data.csv", CSV);
    let b = write_file(dir.path(), "data.json", r#"[{"a":1}]"#);

    let output = run_on_two(&["convert"], &a, &b);

    assert!(!output.status.success());
    assert!(stderr_of(&output).contains("would both write"));
    assert!(
        !dir.path().join("data.parquet").exists(),
        "nothing was written"
    );
}

const CASE_VARIANT_CSV: &str = "value\n111\n";

const CASE_VARIANT_JSON: &str = r#"[{"value":222}]"#;

// Where the destination merges case, 'data.parquet' and 'DATA.parquet' are one
// file, so planning both silently drops a conversion; where it does not, they
// are two files and both must still convert. The directory the test runs in
// decides which of those this host is. The guard runs before any worker starts,
// so the answer cannot depend on how many of them there are.
#[test]
fn rejects_two_inputs_whose_outputs_differ_only_by_case() {
    for jobs in [&["--jobs", "1"][..], &[]] {
        let dir = tempfile::tempdir().expect("tempdir");
        let merges = merges_case(dir.path());
        let a = write_file(dir.path(), "data.csv", CASE_VARIANT_CSV);
        let b = write_file(dir.path(), "DATA.json", CASE_VARIANT_JSON);

        let output = run_on_two(&[&["convert", "--to", "parquet"], jobs].concat(), &a, &b);

        if merges {
            assert!(
                !output.status.success(),
                "one destination for two jobs must be refused: {}",
                stdout_of(&output)
            );
            assert!(stderr_of(&output).contains("would both write"));
            assert_eq!(
                outputs_named(dir.path(), "parquet"),
                Vec::<String>::new(),
                "the batch is refused before anything is written"
            );
        } else {
            assert!(output.status.success(), "stderr: {}", stderr_of(&output));
            assert_eq!(
                outputs_named(dir.path(), "parquet"),
                vec!["DATA.parquet", "data.parquet"],
                "distinct paths stay distinct on a case-sensitive filesystem"
            );
        }
    }
}

#[test]
fn a_case_variant_collision_leaves_an_existing_output_untouched() {
    let dir = tempfile::tempdir().expect("tempdir");
    let merges = merges_case(dir.path());
    let a = write_file(dir.path(), "data.csv", CASE_VARIANT_CSV);
    let b = write_file(dir.path(), "DATA.json", CASE_VARIANT_JSON);
    let sentinel = write_file(dir.path(), "data.parquet", b"not a real parquet file");

    let output = run_on_two(
        &["convert", "--overwrite", "--to", "parquet", "--jobs", "1"],
        &a,
        &b,
    );

    if merges {
        assert!(!output.status.success(), "stdout: {}", stdout_of(&output));
        assert_eq!(
            std::fs::read(&sentinel).unwrap(),
            b"not a real parquet file",
            "a refused batch must not touch the destination"
        );
    } else {
        assert!(output.status.success(), "stderr: {}", stderr_of(&output));
        assert_ne!(
            std::fs::read(&sentinel).unwrap(),
            b"not a real parquet file",
            "a distinct destination is still replaced with --overwrite"
        );
        assert!(dir.path().join("DATA.parquet").is_file());
    }
}

#[cfg(windows)]
#[test]
fn lowercase_expansion_spellings_convert_to_distinct_outputs() {
    let dir = tempfile::tempdir().expect("tempdir");
    let upper = write_file(dir.path(), "\u{130}.csv", "n\n111\n");
    let decomposed = write_file(dir.path(), "i\u{307}.json", "[{\"n\":222}]");
    let output = run_on_two(
        &["convert", "--to", "jsonl", "--jobs", "1"],
        &upper,
        &decomposed,
    );
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert_eq!(
        std::fs::read(dir.path().join("\u{130}.jsonl")).unwrap(),
        b"{\"n\":111}\n"
    );
    assert_eq!(
        std::fs::read(dir.path().join("i\u{307}.jsonl")).unwrap(),
        b"{\"n\":222}\n"
    );
}
