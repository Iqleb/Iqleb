use crate::common::{iqleb, stderr_of, stdout_of, write_file};
use std::path::Path;
use std::process::Output;

fn run(dir: &Path, output: &str, extra: &[&str]) -> Output {
    iqleb()
        .current_dir(dir)
        .args(["convert", "t.csv", "-o", output, "--output-delimiter", ";"])
        .args(extra)
        .output()
        .unwrap()
}

#[test]
fn dry_run_refuses_an_output_delimiter_for_a_target_named_by_the_output_extension() {
    for (output, target) in [
        ("out.json", "JSON"),
        ("out.tsv", "TSV"),
        ("out.parquet", "PARQUET"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        write_file(dir.path(), "t.csv", "a,b\n1,2\n");
        let message = format!(
            "The output delimiter (--output-delimiter on the command line) cannot be configured for {target}; use 'delimited-text' for custom delimiters."
        );
        let real = run(dir.path(), output, &[]);
        assert_eq!(real.status.code(), Some(1), "{output}");
        assert!(stderr_of(&real).contains(&message), "{output}");

        let dry = run(dir.path(), output, &["--dry-run"]);
        assert_eq!(dry.status.code(), Some(1), "{output}: {}", stdout_of(&dry));
        assert!(
            stderr_of(&dry).contains(&message),
            "{output}: {}",
            stderr_of(&dry)
        );
        assert!(!stdout_of(&dry).contains("would convert)"), "{output}");
        assert!(!dir.path().join(output).exists());
    }
}
