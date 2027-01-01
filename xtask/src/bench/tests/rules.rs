use std::path::Path;

use serde_json::{json, Value};

use super::super::runner::{caveats, ending, message, parse, require_smaller_bare_zstd, summary};
use super::super::stats::{iqr, median, percentile, throughput};
use super::super::tools::Tool;
use super::super::workloads::{invocation, Invocation, Job, TABULAR};
use super::WORKLOAD_MATRIX;

fn call(id: &str, tool: &'static str, format: &str, tables: &[String], single: bool) -> Invocation {
    let workload = TABULAR.iter().find(|workload| workload.id == id).unwrap();
    let tool = Tool {
        id: tool,
        path: "program".into(),
        version: String::new(),
        skip: None,
    };
    let job = Job {
        workload,
        format,
        input: Path::new("it's.in"),
        tables,
        single,
    };
    invocation(&tool, &job, Path::new("dir"))
}

#[test]
fn quartiles_interpolate_between_samples() {
    let samples = [40.0, 10.0, 30.0, 20.0];
    assert_eq!(median(&samples), 25.0);
    assert_eq!(iqr(&samples), 15.0);
    assert_eq!(percentile(&samples, 0.95), 38.5);
    assert_eq!(percentile(&[7.0], 0.95), 7.0);
    assert_eq!(throughput(2 * 1_048_576, 500.0), 4.0);
}

#[test]
fn a_summary_keeps_the_worst_and_the_median_memory() {
    let sample = |wall: f64, rss: u64| {
        json!({
            "wall_ms": wall, "throughput_mib_s": 100.0 / wall,
            "peak_rss_bytes": rss, "output_bytes": 9, "exit_code": 0,
        })
    };
    let result = summary(&[sample(10.0, 5), sample(20.0, 7), sample(40.0, 6)]);
    assert_eq!(result["median_wall_ms"], 20.0);
    assert_eq!(result["iqr_wall_ms"], 15.0);
    assert_eq!(result["p95_wall_ms"], 38.0);
    assert_eq!(result["median_throughput_mib_s"], 5.0);
    assert_eq!(result["peak_rss_max_bytes"], 7);
    assert_eq!(result["peak_rss_median_bytes"], 6);
    assert_eq!(result["output_bytes"], 9);
}

#[test]
fn the_workloads_are_the_rows_of_the_specification() {
    let (_, rest) = WORKLOAD_MATRIX.split_once("### Group 1:").unwrap();
    let (section, _) = rest.split_once("### Group 2:").unwrap();
    let rows: Vec<Vec<&str>> = section
        .lines()
        .filter(|line| line.starts_with("| `"))
        .map(|line| line.split(" | ").collect())
        .collect();
    assert_eq!(rows.len(), TABULAR.len());
    for (row, workload) in rows.iter().zip(&TABULAR) {
        assert!(row[0].contains(&format!("`{}`", workload.id)), "{}", row[0]);
        assert!(
            row[2].contains(&format!("`{}`", workload.fixture)),
            "{}",
            row[2]
        );
        let named = row[3].matches('`').count() / 2 - usize::from(row[3].contains("`iqleb`"));
        assert_eq!(named, workload.rivals.len(), "{}", workload.id);
        for rival in workload.rivals {
            assert!(row[3].contains(&format!("`{rival}`")), "{rival}");
        }
        if let Some(codec) = workload.codec {
            assert!(row[1].contains(&format!("--codec {codec}`")), "{}", row[1]);
        }
    }
}

#[test]
fn single_thread_runs_carry_each_tools_own_control() {
    let id = "csv_to_parquet_zstd3";
    let own = call(id, "iqleb", "csv", &[], true);
    let end = &own.argv[own.argv.len() - 5..];
    assert_eq!(end, ["--codec", "zstd:3", "-j", "1", "--json"]);
    assert_eq!(own.env.len(), 3);
    assert!(call(id, "duckdb", "csv", &[], true).argv[2].contains("PRAGMA threads=1;"));
    assert_eq!(
        call(id, "polars", "csv", &[], true).env,
        [("POLARS_MAX_THREADS", "1")]
    );
    let arrow = call(id, "pandas_pyarrow", "csv", &[], true);
    assert!(arrow.argv[2].contains("set_cpu_count(1)"));
    for tool in ["iqleb", "duckdb", "polars", "pandas_pyarrow"] {
        let free = call(id, tool, "csv", &[], false);
        assert!(free.env.is_empty(), "{tool}");
        let text = free.argv.join(" ");
        assert!(
            !text.contains("threads=1") && !text.contains("count(1)") && !text.contains("-j 1")
        );
    }
}

#[test]
fn a_spreadsheet_reader_loads_pyarrow_only_to_write_parquet() {
    for tool in ["python_calamine", "python_openpyxl"] {
        for single in [true, false] {
            let csv = call("xlsx_to_csv", tool, "xlsx", &[], single);
            assert!(!csv.argv[2].contains("pyarrow"), "{tool}");
        }
        let parquet = call("xlsx_to_parquet_snappy", tool, "xlsx", &[], true);
        assert!(parquet.argv[2].contains("set_cpu_count(1)"), "{tool}");
    }
}

#[test]
fn every_rival_uses_the_level_of_the_workload() {
    for (tool, wanted) in [
        ("duckdb", "COMPRESSION zstd, COMPRESSION_LEVEL 3"),
        ("polars", "compression='zstd', compression_level=3"),
        ("pandas_pyarrow", "compression='zstd', compression_level=3"),
    ] {
        let zstd = call("csv_to_parquet_zstd3", tool, "csv", &[], false);
        assert!(zstd.argv[2].contains(wanted), "{tool}");
        let snappy = call("csv_to_parquet_snappy", tool, "csv", &[], false);
        assert!(snappy.argv[2].to_lowercase().contains("snappy"), "{tool}");
    }
}

#[test]
fn duckdb_stays_offline_and_quotes_paths_and_tables() {
    let tables = ["accounts".to_owned(), "orders".to_owned()];
    let all = call(
        "sqlite_all_to_parquet_snappy",
        "duckdb",
        "sqlite",
        &tables,
        false,
    );
    let sql = &all.argv[2];
    assert!(sql.starts_with("SET autoinstall_known_extensions=false; "));
    assert!(sql.contains("ATTACH 'it''s.in' AS source"), "{sql}");
    assert_eq!(sql.matches("COPY source.").count(), 2);
    let own = call(
        "sqlite_all_to_parquet_snappy",
        "iqleb",
        "sqlite",
        &tables,
        false,
    );
    assert!(own
        .argv
        .join(" ")
        .contains("--to parquet --table all --output-dir dir"));
}

fn bare(zstd: u64, snappy: u64) -> Value {
    let entry = |id: &str, bytes: u64| {
        json!({
            "id": id, "tool": "iqleb", "threads_mode": "default", "status": "ok",
            "summary": {"output_bytes": bytes}, "validation": {"passed": true, "details": ""},
        })
    };
    let mut entries = [
        entry("csv_to_parquet_snappy", snappy),
        entry("csv_to_parquet_zstd_bare", zstd),
    ];
    require_smaller_bare_zstd(&mut entries);
    entries[1]["status"].clone()
}

#[test]
fn bare_zstd_has_to_beat_snappy_on_size() {
    assert_eq!(bare(9, 10), "ok");
    assert_eq!(bare(10, 10), "validation_failed");
}

#[test]
fn a_failure_keeps_stdout_and_the_end_of_stderr() {
    assert_eq!(
        message(" warning \n", "{\"error\":1}\n"),
        "{\"error\":1}\nwarning"
    );
    assert_eq!(message(" broken \n", ""), "broken");
    assert_eq!(message("\n", "{\"error\":1}\n"), "{\"error\":1}");
    assert_eq!(message(&format!("{}end", "x".repeat(900)), "").len(), 400);
}

#[test]
fn a_failure_without_a_message_still_says_how_the_program_ended() {
    assert_eq!(
        ending(None, Some(9), 7_200.4, ""),
        "ended by signal 9 after 7200 s"
    );
    assert_eq!(
        ending(Some(1), Some(9), 3.0, "out of room"),
        "ended by signal 9 after 3 s: out of room"
    );
    assert_eq!(ending(Some(3), None, 1.0, ""), "exit 3 without a message");
    assert_eq!(ending(Some(3), None, 1.0, "broken"), "broken");
}

#[test]
fn miller_writes_the_boolean_column_as_booleans() {
    let call = call("csv_to_jsonl", "miller", "csv", &[], false);
    assert!(call.argv.contains(&"$active = boolean($active)".to_owned()));
}

#[test]
fn memory_from_another_counter_is_not_compared() {
    let entry = |tool: &str, rss: u64, notes: &str| {
        json!({
            "id": "csv_to_jsonl", "tool": tool, "threads_mode": "single", "status": "ok",
            "summary": {"median_wall_ms": 10, "peak_rss_max_bytes": rss}, "notes": notes,
        })
    };
    let mut failed = entry("miller", 5, "commit");
    failed["status"] = json!("failed");
    let options = parse(&[]).unwrap();
    let text = caveats(
        &options,
        &[
            entry("iqleb", 10, "working set; IQLEB_CPU_BUDGET=1"),
            entry("polars", 5, "commit"),
            entry("duckdb", 5, "commit"),
            entry("polars", 5, "commit"),
            entry("qsv", 6, "working set"),
            failed,
        ],
    )
    .join("\n");
    assert!(text.contains("The peak memory of duckdb, polars was read from another counter"));
    assert!(text.contains("smaller in memory than Iqleb: qsv in csv_to_jsonl (single)."));
}

#[test]
fn a_rival_that_wins_is_disclosed() {
    let entry = |tool: &str, wall: u64, rss: u64| {
        json!({
            "id": "csv_to_jsonl", "tool": tool, "threads_mode": "single", "status": "ok",
            "summary": {"median_wall_ms": wall, "peak_rss_max_bytes": rss},
        })
    };
    let options = parse(&[]).unwrap();
    let entries = [
        entry("iqleb", 10, 10),
        entry("qsv", 9, 11),
        entry("miller", 11, 9),
    ];
    let text = caveats(&options, &entries).join("\n");
    assert!(
        text.contains("faster than Iqleb: qsv in csv_to_jsonl (single)."),
        "{text}"
    );
    assert!(text.contains("most of a time here is the start of the program"));
    let large = parse(&["--tier".into(), "large".into()]).unwrap();
    assert!(!caveats(&large, &entries).join("\n").contains("smoke files"));
    assert!(text.contains("smaller in memory than Iqleb: miller in csv_to_jsonl (single)."));
}
