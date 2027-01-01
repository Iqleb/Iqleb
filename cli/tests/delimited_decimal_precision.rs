use crate::common::{has_four_logical_cpus, iqleb, write_file};
use serde_json::Value;
use std::fmt::Write as _;
use std::path::Path;
use std::process::{Command, Output};

const MARKER_KEY: &str = "IQLEB_TEXT_PARALLEL_TEST_MARKER";

pub(crate) fn plain() -> Command {
    let mut cmd = iqleb();
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("IQLEB_TEXT_PARALLEL_") {
            cmd.env_remove(key);
        }
    }
    cmd.env("IQLEB_CPU_BUDGET", "4")
        .env("IQLEB_MEMORY_BUDGET_MB", "2048");
    cmd
}

fn convert(input: &Path, to: &str, extra: &[&str]) -> (Output, Value) {
    let output = input.with_file_name(format!("out.{to}"));
    let result = plain()
        .args(["convert", "--to", to, "--overwrite", "--json"])
        .args(extra)
        .arg(input)
        .arg("--output")
        .arg(&output)
        .output()
        .unwrap();
    let json = serde_json::from_slice(&result.stdout).unwrap_or(Value::Null);
    (result, json)
}

fn rounded(columns: &[(&str, u64)]) -> Vec<String> {
    let total: u64 = columns.iter().map(|(_, count)| count).sum();
    let listed = columns
        .iter()
        .map(|(name, count)| format!("'{name}' ({count})"))
        .collect::<Vec<_>>()
        .join(", ");
    let noun = if total == 1 { "decimal" } else { "decimals" };
    vec![format!(
        "Rounded {total} {noun} to the nearest double-precision number in {listed} \u{2014} a float64 column holds only about 15 significant digits."
    )]
}

fn precision_notes(notes: &Value) -> Vec<String> {
    notes
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|note| note.contains("a float64 column"))
        .map(str::to_string)
        .collect()
}

fn precision(json: &Value) -> Vec<String> {
    precision_notes(&json["results"][0]["notes"])
}

fn inspected(input: &Path) -> Value {
    let result = plain()
        .args(["inspect", "--json"])
        .arg(input)
        .output()
        .unwrap();
    assert!(result.status.success());
    serde_json::from_slice(&result.stdout).unwrap()
}

fn inspect_precision(input: &Path) -> Vec<String> {
    precision_notes(&inspected(input)["notes"])
}

const ISSUE_FILE: &str = "amount\n99999999999999.99\n12345678901234.56\n0.1234567890123456789\n";

#[test]
fn the_issue_file_names_the_column_and_counts_the_two_changed_cells() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "a.csv", ISSUE_FILE);
    for to in ["tsv", "jsonl", "json", "parquet", "arrow", "xlsx"] {
        let (result, json) = convert(&input, to, &[]);
        assert!(result.status.success(), "{to}");
        assert_eq!(precision(&json), rounded(&[("amount", 2)]), "{to}");
    }
    assert_eq!(
        std::fs::read_to_string(dir.path().join("out.tsv")).unwrap(),
        "amount\n99999999999999.98\n12345678901234.56\n0.12345678901234568\n"
    );
}

#[test]
fn the_note_text_names_the_column_and_the_count() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "a.csv", ISSUE_FILE);
    let result = plain()
        .args(["convert", "--to", "tsv", "--overwrite"])
        .arg(&input)
        .arg("--output")
        .arg(dir.path().join("out.tsv"))
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(
        stderr
            .contains("Rounded 2 decimals to the nearest double-precision number in 'amount' (2)"),
        "{stderr}"
    );
}

#[test]
fn values_a_double_holds_exactly_raise_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "exact.csv",
        "v\n12345678901234.56\n0.1\n1e5\n-0.0\n7\n0.30000000000000004\n+0.30000000000000004\n1.50000000000000000\n1E5\n1.000000000000000e5\n-12345678901234.56\n.30000000000000004\n",
    );
    let (result, json) = convert(&input, "tsv", &[]);
    assert!(result.status.success());
    assert!(precision(&json).is_empty(), "{json}");
    assert!(json["results"][0]["notes"]
        .as_array()
        .is_none_or(Vec::is_empty));
    assert!(inspect_precision(&input).is_empty());
    let (result, _) = convert(&input, "tsv", &["--fail-on-loss"]);
    assert!(result.status.success());
}

#[test]
fn signs_exponents_and_seventeen_digit_values_are_counted_by_their_digits() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "forms.csv",
        "v\n99999999999999.99\n-99999999999999.99\n+99999999999999.99\n0.1234567890123456789\n9.9999999999999999e13\n0.30000000000000004\n+0.30000000000000004\n1.50000000000000000\n1E5\n-0.0\n0.1\n12345678901234.56\n1.2345678901234567e-5\n",
    );
    let (result, json) = convert(&input, "jsonl", &[]);
    assert!(result.status.success());
    assert_eq!(precision(&json), rounded(&[("v", 6)]));
    assert_eq!(inspect_precision(&input), rounded(&[("v", 6)]));
    let info = inspected(&input);
    assert_eq!(info["columns"][0]["type"], "float");
}

#[test]
fn a_lossy_cell_after_the_inference_sample_is_counted() {
    let dir = tempfile::tempdir().unwrap();
    let mut content = String::from("v\n");
    for row in 0..12_000 {
        writeln!(content, "{row}.5").unwrap();
    }
    content.push_str("99999999999999.99\n");
    let input = write_file(dir.path(), "late.csv", content);
    let (result, json) = convert(&input, "tsv", &[]);
    assert!(result.status.success());
    assert_eq!(precision(&json), rounded(&[("v", 1)]));
}

#[test]
fn only_float_columns_are_named_and_each_is_counted_apart() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "two.csv",
        "a,b,c\n99999999999999.99,0.1,99999999999999.99\n1.5,0.2,99999999999999.99\n99999999999999.99,0.3,hello\n",
    );
    let (_, json) = convert(&input, "tsv", &[]);
    assert_eq!(precision(&json), rounded(&[("a", 2)]));
}

fn large_file(dir: &Path) -> std::path::PathBuf {
    let mut content = String::from("id,amount\n");
    for row in 0..60_000u64 {
        let amount = match row % 1000 {
            0 => format!("{}.99", 99_999_999_999_990 + row),
            1 => format!("{}.5", row),
            _ => format!("{row}.25"),
        };
        writeln!(content, "{row},{amount}").unwrap();
    }
    write_file(dir, "large.csv", content)
}

#[test]
fn the_parallel_reader_counts_the_same_cells_as_the_sequential_one() {
    let dir = tempfile::tempdir().unwrap();
    let input = large_file(dir.path());
    let marker = dir.path().join("marker");
    let (result, sequential) = {
        let mut cmd = plain();
        cmd.env("IQLEB_TEXT_PARALLEL_MIN_BYTES", "999999999")
            .args(["convert", "--to", "jsonl", "--overwrite", "--json"])
            .arg(&input)
            .arg("--output")
            .arg(dir.path().join("sequential.jsonl"));
        let result = cmd.output().unwrap();
        let json = serde_json::from_slice(&result.stdout).unwrap();
        (result, json)
    };
    assert!(result.status.success());
    let result = plain()
        .env("IQLEB_TEXT_PARALLEL_MIN_BYTES", "1")
        .env("IQLEB_TEXT_PARALLEL_CHUNK_BYTES", "65536")
        .env(MARKER_KEY, &marker)
        .args(["convert", "--to", "jsonl", "--overwrite", "--json"])
        .arg(&input)
        .arg("--output")
        .arg(dir.path().join("parallel.jsonl"))
        .output()
        .unwrap();
    assert!(result.status.success());
    if !marker.exists() {
        assert!(
            !has_four_logical_cpus(),
            "parallel text reader left no marker"
        );
        return;
    }
    let parallel: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(precision(&sequential), rounded(&[("amount", 60)]));
    assert_eq!(precision(&parallel), rounded(&[("amount", 60)]));
    assert_eq!(
        std::fs::read(dir.path().join("sequential.jsonl")).unwrap(),
        std::fs::read(dir.path().join("parallel.jsonl")).unwrap()
    );
}

#[test]
fn fail_on_loss_refuses_a_lossy_column_and_keeps_an_existing_output() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "a.csv", ISSUE_FILE);
    let output = dir.path().join("out.tsv");
    std::fs::write(&output, "keep").unwrap();
    let (result, json) = convert(&input, "tsv", &["--fail-on-loss"]);
    assert!(!result.status.success());
    assert_eq!(json["results"][0]["errorKind"], "fidelity-loss");
    assert_eq!(
        json["results"][0]["errorFields"]["kinds"],
        "decimalPrecision"
    );
    assert_eq!(std::fs::read_to_string(&output).unwrap(), "keep");
}

#[test]
fn inspect_shows_the_same_note_as_convert() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "a.csv", ISSUE_FILE);
    let (_, json) = convert(&input, "tsv", &[]);
    assert_eq!(inspect_precision(&input), precision(&json));
    assert_eq!(inspect_precision(&input), rounded(&[("amount", 2)]));
}

#[test]
fn a_cell_the_writer_prints_with_other_digits_is_counted_even_when_both_spellings_identify_the_double(
) {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "tie.csv", "v\n94561355992098.63\n1.5\n");
    let (result, json) = convert(&input, "tsv", &[]);
    assert!(result.status.success());
    assert_eq!(precision(&json), rounded(&[("v", 1)]));
    assert_eq!(
        std::fs::read_to_string(dir.path().join("out.tsv")).unwrap(),
        "v\n94561355992098.62\n1.5\n"
    );
}

#[test]
fn streaming_to_standard_output_reports_the_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "a.csv", ISSUE_FILE);
    let result = plain()
        .args(["convert", "--to", "jsonl", "--output", "-"])
        .arg(&input)
        .output()
        .unwrap();
    assert!(result.status.success());
    assert!(String::from_utf8_lossy(&result.stdout).contains("99999999999999.98"));
    assert!(String::from_utf8_lossy(&result.stderr).contains("'amount' (2)"));
}

#[test]
fn the_note_sits_beside_the_other_reader_notes() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "both.csv",
        "m,a\nN/A,99999999999999.99\n1,1.5\n",
    );
    let (result, json) = convert(&input, "tsv", &[]);
    assert!(result.status.success());
    assert_eq!(precision(&json), rounded(&[("a", 1)]));
    assert_eq!(json["results"][0]["notes"].as_array().unwrap().len(), 2);
}

fn generated_rows(rows: usize) -> String {
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = move || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        state >> 11
    };
    let mut content = String::from("v\n");
    for _ in 0..rows {
        let whole = 10_000_000_000_000 + next() % 90_000_000_000_000;
        writeln!(content, "{whole}.{:02}", next() % 100).unwrap();
    }
    content
}

fn significant(cell: &str) -> String {
    cell.split(['e', 'E'])
        .next()
        .unwrap_or_default()
        .chars()
        .filter(char::is_ascii_digit)
        .collect::<String>()
        .trim_matches('0')
        .to_string()
}

fn changed_in_prefix(input: &Path, output: &Path, rows: usize) -> u64 {
    let before = std::fs::read_to_string(input).unwrap();
    let after = std::fs::read_to_string(output).unwrap();
    before
        .lines()
        .zip(after.lines())
        .skip(1)
        .take(rows)
        .filter(|(a, b)| significant(a) != significant(b))
        .count() as u64
}

fn noted_count(notes: &[String]) -> u64 {
    notes.first().map_or(0, |note| {
        let open = note.rfind('(').unwrap();
        note[open + 1..note.rfind(')').unwrap()]
            .replace(',', "")
            .parse()
            .unwrap()
    })
}

fn parallel(jobs: &str) -> Command {
    let mut cmd = plain();
    cmd.env("IQLEB_TEXT_PARALLEL_MIN_BYTES", "1")
        .env("IQLEB_TEXT_PARALLEL_CHUNK_BYTES", "65536")
        .env("IQLEB_TEXT_PARALLEL_JOBS", jobs);
    cmd
}

#[test]
fn inspect_counts_exactly_the_rows_it_scans_the_same_way_every_time() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "big.csv", generated_rows(400_000));
    let output = dir.path().join("big.tsv");
    let result = plain()
        .args(["convert", "--to", "tsv", "--overwrite"])
        .arg(&input)
        .arg("--output")
        .arg(&output)
        .output()
        .unwrap();
    assert!(result.status.success());
    let mut seen = Vec::new();
    for jobs in ["1", "2", "4", "4", "4", "4", "4", "4"] {
        let result = parallel(jobs)
            .args(["inspect", "--json"])
            .arg(&input)
            .output()
            .unwrap();
        assert!(result.status.success());
        let json: Value = serde_json::from_slice(&result.stdout).unwrap();
        let rows = json["statsScope"]["rows"].as_u64().unwrap() as usize;
        seen.push((rows, noted_count(&precision_notes(&json["notes"]))));
    }
    let (rows, count) = seen[0];
    assert!(rows > 0 && rows < 400_000, "{seen:?}");
    assert!(seen.iter().all(|run| *run == (rows, count)), "{seen:?}");
    assert_eq!(count, changed_in_prefix(&input, &output, rows), "{seen:?}");
}

#[test]
fn convert_counts_the_whole_file_with_any_number_of_workers() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "big.csv", generated_rows(400_000));
    let output = dir.path().join("out.tsv");
    let mut counts = Vec::new();
    for jobs in ["1", "2", "4"] {
        let result = parallel(jobs)
            .args(["convert", "--to", "tsv", "--overwrite", "--json"])
            .arg(&input)
            .arg("--output")
            .arg(&output)
            .output()
            .unwrap();
        assert!(result.status.success());
        let json: Value = serde_json::from_slice(&result.stdout).unwrap();
        counts.push(noted_count(&precision(&json)));
    }
    let expected = changed_in_prefix(&input, &output, 400_000);
    assert!(expected > 1_000);
    assert_eq!(counts, [expected; 3]);
}

#[test]
fn every_cell_shape_is_counted_like_the_writer_prints_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = 0x2545_F491_4F6C_DD1D_u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let mut content = String::from("v\n");
    for row in 0..30_000u64 {
        let wide = (next() >> 11) as f64 / 9_007_199_254_740_992.0 * 2e6 - 1e6;
        let ties = 7e13 + (next() % 70_000_000_000_000) as f64 / 100.0;
        let cell = match row % 8 {
            0 => format!("{wide}"),
            1 => format!("{wide}{}", next() % 10),
            2 => format!("{ties:.2}"),
            3 => format!("{wide:e}"),
            4 => format!("{wide:+}"),
            5 => format!(" {wide} "),
            6 => format!("0.{:019}", next() % 10_000_000_000_000_000_000),
            _ => format!("{}.{}", next() % 1_000_000_000_000_000, next() % 1_000),
        };
        writeln!(content, "{cell}").unwrap();
    }
    let input = write_file(dir.path(), "shapes.csv", content);
    let (result, json) = convert(&input, "tsv", &[]);
    assert!(result.status.success());
    let expected = changed_in_prefix(&input, &dir.path().join("out.tsv"), 30_000);
    assert!(expected > 5_000);
    assert_eq!(noted_count(&precision(&json)), expected);
}

fn changed_cells_in(dir: &Path, name: &str, cells: &[&str]) -> u64 {
    let mut content = String::from("v\n1.5\n");
    for cell in cells {
        writeln!(content, "{cell}").unwrap();
    }
    let input = write_file(dir, name, content);
    let (result, json) = convert(&input, "tsv", &[]);
    assert!(result.status.success(), "{cells:?}");
    precision(&json)
        .first()
        .map_or(0, |note| noted_count(std::slice::from_ref(note)))
}

#[test]
fn cells_at_every_byte_length_around_the_exact_arithmetic_limits_are_counted_by_their_digits() {
    let dir = tempfile::tempdir().unwrap();
    let cells = [
        ("9007199254740992", 0),
        ("0.12345678901234", 0),
        ("-0.1234567890123", 0),
        ("-1234567890123.4", 0),
        ("0.1234567890123456", 0),
        ("1.900000000000000000", 0),
        ("1.9000000000000000000", 0),
        ("1.90000000000000000000", 0),
        ("123456789012345.6789", 1),
        ("1234567890123456.789", 1),
        ("99999999999999.9999999", 1),
        ("1.234567890123456789e5", 1),
    ];
    for (cell, expected) in cells {
        assert_eq!(
            changed_cells_in(dir.path(), "cell.csv", &[cell]),
            expected,
            "{cell} ({} bytes)",
            cell.len()
        );
    }
    let all: Vec<&str> = cells.iter().map(|(cell, _)| *cell).collect();
    assert_eq!(changed_cells_in(dir.path(), "all.csv", &all), 4);
}

#[test]
fn cells_next_to_two_to_the_fifty_second_are_counted_by_their_digits() {
    let dir = tempfile::tempdir().unwrap();
    let cells = [
        ("4503599627370496", 0),
        ("4503599627370497", 0),
        ("4503599627370495", 0),
        ("4503599627370495.5", 0),
        ("4503599627370496.5", 1),
        ("-4503599627370496.5", 1),
        ("1125899906842624.05", 1),
    ];
    for (cell, expected) in cells {
        assert_eq!(
            changed_cells_in(dir.path(), "cell.csv", &[cell]),
            expected,
            "{cell}"
        );
    }
}

#[test]
fn an_integer_past_two_to_the_fifty_third_keeps_the_column_text_without_a_note() {
    let dir = tempfile::tempdir().unwrap();
    for cell in ["9007199254740993", "9007199254740995"] {
        let input = write_file(dir.path(), "big.csv", format!("v\n1.5\n{cell}\n"));
        let (result, json) = convert(&input, "tsv", &[]);
        assert!(result.status.success());
        assert!(precision(&json).is_empty(), "{cell}");
        assert_eq!(inspected(&input)["columns"][0]["type"], "string", "{cell}");
    }
}
