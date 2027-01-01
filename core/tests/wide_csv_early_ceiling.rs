use iqleb_core::{convert, convert_to_writer, ConvertOptions, CsvOptions, OutputFormat};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const JSON_SENTENCE: &str = "JSON and JSONL output supports up to 4,096 columns, the most Iqleb can read back; this file has";
const EXCEL_SENTENCE: &str = "Excel format supports up to 16,384 columns; this file has";
const ODS_SENTENCE: &str = "ODS output holds at most 16,384 columns; this file has";
const PARQUET_SENTENCE: &str = "Parquet schema encoders";
const CHILD: &str = "IQLEB_WIDE_CEILING_CHILD";
const JSON_COLUMNS: usize = 4_096;
const EXCEL_COLUMNS: usize = 16_384;

fn wide_csv(dir: &Path, name: &str, columns: usize, rows: usize) -> PathBuf {
    let header = (0..columns)
        .map(|i| format!("c{i}"))
        .collect::<Vec<_>>()
        .join(",");
    let row = (0..columns)
        .map(|i| (i % 97).to_string())
        .collect::<Vec<_>>()
        .join(",");
    let mut text = header + "\n";
    for _ in 0..rows {
        text.push_str(&row);
        text.push('\n');
    }
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    path
}

fn refusal(input: &Path, to: OutputFormat) -> String {
    refusal_with(input, to, CsvOptions::default())
}

fn refusal_with(input: &Path, to: OutputFormat, csv: CsvOptions) -> String {
    let output = input.with_extension(to.extension());
    let options = ConvertOptions {
        to,
        csv,
        ..Default::default()
    };
    convert(input, &output, &options, |_| {})
        .expect_err("a file over the ceiling is refused")
        .to_string()
}

fn converts(input: &Path, to: OutputFormat) {
    let output = input.with_extension(to.extension());
    let options = ConvertOptions {
        to,
        ..Default::default()
    };
    convert(input, &output, &options, |_| {}).expect("a file at the ceiling converts");
}

#[test]
fn each_fixed_ceiling_admits_its_limit_and_refuses_one_more() {
    let dir = tempfile::tempdir().unwrap();
    for (to, limit, sentence) in [
        (OutputFormat::Json, 4_096, JSON_SENTENCE),
        (OutputFormat::Jsonl, 4_096, JSON_SENTENCE),
        (OutputFormat::Xlsx, 16_384, EXCEL_SENTENCE),
        (OutputFormat::Ods, 16_384, ODS_SENTENCE),
    ] {
        converts(&wide_csv(dir.path(), "at.csv", limit, 2), to);
        let message = refusal(&wide_csv(dir.path(), "over.csv", limit + 1, 2), to);
        assert!(message.contains(sentence), "{to:?}: {message}");
    }
}

#[test]
fn the_refusal_keeps_the_digit_grouping_of_the_late_check() {
    let dir = tempfile::tempdir().unwrap();
    let input = wide_csv(dir.path(), "wide.csv", 20_000, 2);
    let message = refusal(&input, OutputFormat::Xlsx);
    assert!(
        message.ends_with("20,000 columns. Convert to CSV or Parquet instead."),
        "{message}"
    );
    let message = refusal(&input, OutputFormat::Ods);
    assert!(
        message.ends_with("this file has 20,000. Convert to CSV or Parquet instead."),
        "{message}"
    );
}

#[test]
fn the_header_count_follows_the_declared_dialect() {
    let dir = tempfile::tempdir().unwrap();
    let cells = (0..=JSON_COLUMNS)
        .map(|i| format!("c{i}"))
        .collect::<Vec<_>>();
    let tab = dir.path().join("tab.tsv");
    std::fs::write(
        &tab,
        format!("{}\n{}\n", cells.join("\t"), cells.join("\t")),
    )
    .unwrap();
    assert!(refusal(&tab, OutputFormat::Jsonl).contains(JSON_SENTENCE));
    let quoted = dir.path().join("quoted.csv");
    let narrow = (0..4_096).map(|i| format!("c{i}")).collect::<Vec<_>>();
    let header = format!("\"a,b\",{}", narrow[1..].join(","));
    std::fs::write(&quoted, format!("{header}\n{}\n", narrow.join(","))).unwrap();
    converts(&quoted, OutputFormat::Jsonl);
    let bom = dir.path().join("bom.csv");
    std::fs::write(
        &bom,
        format!("\u{feff}{}\r\n{}\r\n", cells.join(","), cells.join(",")),
    )
    .unwrap();
    assert!(refusal(&bom, OutputFormat::Json).contains(JSON_SENTENCE));
}

#[test]
fn a_headerless_file_counts_its_first_row() {
    let dir = tempfile::tempdir().unwrap();
    let row = (0..=JSON_COLUMNS)
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let input = dir.path().join("plain.csv");
    std::fs::write(&input, format!("{row}\n{row}\n")).unwrap();
    let csv = CsvOptions {
        has_header: false,
        ..Default::default()
    };
    assert!(refusal_with(&input, OutputFormat::Jsonl, csv).contains(JSON_SENTENCE));
}

#[test]
fn a_wide_file_still_converts_to_a_target_without_a_ceiling() {
    let dir = tempfile::tempdir().unwrap();
    let input = wide_csv(dir.path(), "wide.csv", 20_000, 3);
    converts(&input, OutputFormat::Tsv);
    converts(&input, OutputFormat::Arrow);
    converts(&input, OutputFormat::Parquet);
}

#[test]
fn streaming_to_json_lines_refuses_a_wide_file_by_the_same_sentence() {
    let dir = tempfile::tempdir().unwrap();
    let input = wide_csv(dir.path(), "wide.csv", 5_000, 2);
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    let mut sink = Vec::new();
    let error = convert_to_writer(&input, &options, &mut sink, |_| {}).unwrap_err();
    assert!(error.to_string().contains(JSON_SENTENCE), "{error}");
    assert!(sink.is_empty());
}

#[cfg(unix)]
fn assert_child_passes(test: &str) {
    use std::process::{Command, Stdio};
    let cap = if cfg!(target_os = "linux") {
        "ulimit -v 1572864 && "
    } else {
        ""
    };
    let output = Command::new("sh")
        .arg("-c")
        .arg(format!(r#"{cap}exec "$0" "$1" --nocapture"#))
        .arg(std::env::current_exe().unwrap())
        .arg(test)
        .env(CHILD, "1")
        .stdin(Stdio::null())
        .output()
        .expect("spawn the bounded child");
    assert!(
        output.status.success(),
        "{test}: {:?}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
}

#[cfg(unix)]
#[test]
fn a_large_wide_file_is_refused_at_once_under_an_address_space_bound() {
    assert_child_passes("large_wide_file_child");
}

#[test]
fn large_wide_file_child() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = wide_csv(dir.path(), "large.csv", 4 * EXCEL_COLUMNS, 200);
    let plain = dir.path().join("large.txt");
    std::fs::copy(&input, &plain).unwrap();
    for (to, sentence) in [
        (OutputFormat::Json, JSON_SENTENCE),
        (OutputFormat::Jsonl, JSON_SENTENCE),
        (OutputFormat::Xlsx, EXCEL_SENTENCE),
        (OutputFormat::Ods, ODS_SENTENCE),
        (OutputFormat::Parquet, PARQUET_SENTENCE),
    ] {
        let started = Instant::now();
        let message = refusal(&input, to);
        assert!(message.contains(sentence), "{to:?}: {message}");
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "{to:?} took {:?}",
            started.elapsed()
        );
    }
    let started = Instant::now();
    let message = refusal(&plain, OutputFormat::Jsonl);
    assert!(message.contains(JSON_SENTENCE), "{message}");
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "plain text took {:?}",
        started.elapsed()
    );
    let semicolon = CsvOptions {
        delimiter: Some(b';'),
        ..Default::default()
    };
    for (name, delimiter, directive, csv) in [
        ("directive.csv", ';', "sep=;\n", CsvOptions::default()),
        ("declared.csv", ';', "", semicolon),
        ("pipes.psv", '|', "", CsvOptions::default()),
    ] {
        let path = dir.path().join(name);
        wide_delimited(&path, delimiter, directive, 4 * EXCEL_COLUMNS, 200);
        let started = Instant::now();
        let message = refusal_with(&path, OutputFormat::Jsonl, csv);
        assert!(message.contains(JSON_SENTENCE), "{name}: {message}");
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "{name} took {:?}",
            started.elapsed()
        );
    }
    let started = Instant::now();
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    let error = convert_to_writer(&input, &options, Vec::new(), |_| {}).unwrap_err();
    assert!(error.to_string().contains(JSON_SENTENCE), "{error}");
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "streaming took {:?}",
        started.elapsed()
    );
}

#[test]
fn a_wide_plain_text_table_is_refused_by_the_header_too() {
    let dir = tempfile::tempdir().unwrap();
    let cells = (0..=JSON_COLUMNS)
        .map(|i| format!("c{i}"))
        .collect::<Vec<_>>();
    let input = dir.path().join("wide.txt");
    std::fs::write(
        &input,
        format!("{}\n{}\n", cells.join(","), cells.join(",")),
    )
    .unwrap();
    assert!(refusal(&input, OutputFormat::Jsonl).contains(JSON_SENTENCE));
}

fn csv_with_header(path: &Path, directive: &str, delimiter: char, columns: usize) {
    let cells = (0..columns).map(|i| format!("c{i}")).collect::<Vec<_>>();
    let line = cells.join(&delimiter.to_string());
    std::fs::write(path, format!("{directive}{line}\n{line}\n")).unwrap();
}

#[test]
fn every_declared_or_fixed_delimiter_is_counted_in_the_header() {
    let dir = tempfile::tempdir().unwrap();
    let semicolons = dir.path().join("semicolons.csv");
    csv_with_header(&semicolons, "", ';', JSON_COLUMNS + 1);
    let declared = CsvOptions {
        delimiter: Some(b';'),
        ..Default::default()
    };
    assert!(refusal_with(&semicolons, OutputFormat::Jsonl, declared).contains(JSON_SENTENCE));
    let pipes = dir.path().join("pipes.psv");
    csv_with_header(&pipes, "", '|', JSON_COLUMNS + 1);
    assert!(refusal(&pipes, OutputFormat::Json).contains(JSON_SENTENCE));
    let at_limit = dir.path().join("limit.psv");
    csv_with_header(&at_limit, "", '|', JSON_COLUMNS);
    converts(&at_limit, OutputFormat::Jsonl);
}

#[test]
fn a_separator_directive_is_skipped_before_the_header_is_counted() {
    let dir = tempfile::tempdir().unwrap();
    let over = dir.path().join("over.csv");
    csv_with_header(&over, "sep=;\n", ';', JSON_COLUMNS + 1);
    assert!(refusal(&over, OutputFormat::Jsonl).contains(JSON_SENTENCE));
    let at_limit = dir.path().join("limit.csv");
    csv_with_header(&at_limit, "sep=;\n", ';', JSON_COLUMNS);
    converts(&at_limit, OutputFormat::Jsonl);
}

#[test]
fn a_wide_file_with_a_repeated_header_name_gets_the_column_sentence_where_a_target_has_a_ceiling() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("repeated.csv");
    let mut cells = (0..=JSON_COLUMNS)
        .map(|i| format!("c{i}"))
        .collect::<Vec<_>>();
    cells[1] = "c0".to_string();
    let line = cells.join(",");
    std::fs::write(&input, format!("{line}\n{line}\n")).unwrap();
    assert!(refusal(&input, OutputFormat::Jsonl).contains(JSON_SENTENCE));
    let message = refusal(&input, OutputFormat::Tsv);
    assert!(message.contains("c0"), "{message}");
    assert!(!message.contains(JSON_SENTENCE), "{message}");
}

#[cfg(unix)]
#[test]
fn a_lowered_memory_budget_refuses_for_parquet_from_the_header_at_once() {
    use std::process::{Command, Stdio};
    let output = Command::new(std::env::current_exe().unwrap())
        .arg("lowered_budget_parquet_child")
        .arg("--exact")
        .arg("--nocapture")
        .env(CHILD, "1")
        .env("IQLEB_MEMORY_BUDGET_MB", "256")
        .stdin(Stdio::null())
        .output()
        .expect("spawn the lowered-budget child");
    assert!(
        output.status.success(),
        "{:?}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn lowered_budget_parquet_child() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = wide_csv(dir.path(), "lowered.csv", 20_000, 600);
    let started = Instant::now();
    let message = refusal(&input, OutputFormat::Parquet);
    assert!(message.contains(PARQUET_SENTENCE), "{message}");
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "took {:?}",
        started.elapsed()
    );
}

fn wide_delimited(path: &Path, delimiter: char, directive: &str, columns: usize, rows: usize) {
    let separator = delimiter.to_string();
    let header = (0..columns)
        .map(|i| format!("c{i}"))
        .collect::<Vec<_>>()
        .join(&separator);
    let row = vec!["1"; columns].join(&separator);
    let mut text = format!("{directive}{header}\n");
    for _ in 0..rows {
        text.push_str(&row);
        text.push('\n');
    }
    std::fs::write(path, text).unwrap();
}
