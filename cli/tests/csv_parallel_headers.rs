use crate::common::{has_four_logical_cpus, iqleb, listing, stderr_of, write_file};
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output};

const MARKER_KEY: &str = "IQLEB_TEXT_PARALLEL_TEST_MARKER";

fn conversion(input: &Path, output: &Path, sequential: bool) -> Command {
    let mut cmd = iqleb();
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("IQLEB_TEXT_PARALLEL_") {
            cmd.env_remove(key);
        }
    }
    cmd.env("IQLEB_CPU_BUDGET", "4")
        .env("IQLEB_MEMORY_BUDGET_MB", "2048")
        .args(["convert", "--to", "json", "--all-strings", "--overwrite"])
        .arg(input)
        .arg("--output")
        .arg(output);
    if sequential {
        cmd.env("IQLEB_TEXT_PARALLEL_MIN_BYTES", "999999999");
    }
    cmd
}

fn assert_success(output: &Output) {
    assert!(output.status.success(), "{}", stderr_of(output));
}

fn assert_parallel_success(output: &Output, marker: &Path) -> bool {
    assert_success(output);
    if !marker.exists() {
        assert!(
            !has_four_logical_cpus(),
            "parallel text reader left no marker"
        );
        let _ = writeln!(
            std::io::stderr(),
            "skipping: parallel text reader needs four logical CPUs"
        );
        return false;
    }
    let jobs: usize = std::fs::read_to_string(marker)
        .expect("parallel reader marker")
        .trim()
        .parse()
        .expect("parallel reader worker count");
    assert!(jobs >= 2, "parallel reader used only {jobs} workers");
    true
}

fn assert_large_header_equivalence(header: &str, names: [&str; 2]) {
    let dir = tempfile::tempdir().unwrap();
    let payload = "x".repeat(180);
    let mut content = String::from(header);
    for row in 0..50_000 {
        use std::fmt::Write as _;
        writeln!(content, "{row},{payload}").unwrap();
    }
    assert!(content.len() > 9_000_000);
    let input = write_file(dir.path(), "input.csv", content);
    let sequential = dir.path().join("sequential.json");
    let parallel = dir.path().join("parallel.json");
    assert_success(&conversion(&input, &sequential, true).output().unwrap());
    let marker = parallel.with_extension("parallel-workers");
    let marker_text = marker.to_str().expect("parallel reader marker path");
    let parallel_result = conversion(&input, &parallel, false)
        .env(MARKER_KEY, marker_text)
        .output()
        .unwrap();
    if !assert_parallel_success(&parallel_result, &marker) {
        return;
    }

    for path in [&sequential, &parallel] {
        let rows: Vec<serde_json::Value> =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(rows.len(), 50_000, "{}: {header:?}", path.display());
        for (index, row) in rows.iter().enumerate() {
            let expected = serde_json::json!({names[0]: index.to_string(), names[1]: payload});
            assert_eq!(*row, expected, "{}: row {index}", path.display());
        }
    }
    assert!(
        std::fs::read(&sequential).unwrap() == std::fs::read(&parallel).unwrap(),
        "parallel and sequential JSON bytes differ for {header:?}"
    );

    if cfg!(debug_assertions)
        && std::thread::available_parallelism().is_ok_and(|jobs| jobs.get() > 1)
    {
        std::fs::write(&parallel, b"old complete output").unwrap();
        let output = conversion(&input, &parallel, false)
            .env("IQLEB_TEXT_PARALLEL_TEST_EXIT_RANGE", "1")
            .output()
            .unwrap();
        assert!(
            !output.status.success(),
            "parallel reader was not exercised"
        );
        assert!(stderr_of(&output).contains("parallel text worker"));
        assert_eq!(std::fs::read(&parallel).unwrap(), b"old complete output");
    }
}

#[test]
fn large_csv_leading_blank_header_matches_sequential() {
    assert_large_header_equivalence("\nid,name\n", ["id", "name"]);
}

#[test]
fn large_csv_bom_multiline_header_matches_sequential() {
    assert_large_header_equivalence(
        "\u{feff}\"first\ncolumn\",name\n",
        ["first\ncolumn", "name"],
    );
}

#[test]
fn large_csv_header_prefixes_match_sequential_lexical_rules() {
    for (header, names) in [
        ("\u{feff}id,name\n", ["id", "name"]),
        (
            "\r\n\r\n\"first\r\ncolumn\",name\r\n",
            ["first\r\ncolumn", "name"],
        ),
        (
            "\u{feff}\r\n\n\r\"first\r\n\"\"column\"\"\",name\r\n",
            ["first\r\n\"column\"", "name"],
        ),
        (
            "\u{feff}\r\r\"first\rcolumn\",name\r",
            ["first\rcolumn", "name"],
        ),
        ("\n ,name\n", ["column_1", "name"]),
        ("\n\"\",name\n", ["column_1", "name"]),
    ] {
        assert_large_header_equivalence(header, names);
    }
}

#[test]
fn malformed_large_csv_preserves_existing_output_in_both_modes() {
    let dir = tempfile::tempdir().unwrap();
    let row = format!("1,{}\n", "x".repeat(180));
    let content = format!(
        "\u{feff}\n\"first\ncolumn\",name\n{}2,bad,extra\n",
        row.repeat(50_000)
    );
    assert!(content.len() > 9_000_000);
    let input = write_file(dir.path(), "malformed.csv", content);
    let output = dir.path().join("output.json");
    for sequential in [true, false] {
        std::fs::write(&output, b"old complete output").unwrap();
        let result = conversion(&input, &output, sequential).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(std::fs::read(&output).unwrap(), b"old complete output");
        assert_eq!(listing(dir.path()), ["malformed.csv", "output.json"]);
    }
}

#[test]
fn a_sequential_conversion_fails_the_parallel_check() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "input.csv", "id,name\n1,a\n");
    let output = dir.path().join("output.json");
    let marker = output.with_extension("parallel-workers");
    let result = conversion(&input, &output, false)
        .env(MARKER_KEY, &marker)
        .output()
        .unwrap();
    let outcome = std::panic::catch_unwind(|| assert_parallel_success(&result, &marker));
    assert_eq!(outcome.is_err(), has_four_logical_cpus());
}
