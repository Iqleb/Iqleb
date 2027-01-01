use super::support::*;
use crate::common;
use common::write_file;
use iqleb_core::{OutputFormat, StatsSource};
use std::path::{Path, PathBuf};

fn long_csv(dir: &Path, rows: usize) -> PathBuf {
    let mut text = String::from("i,s\n");
    for i in 0..rows {
        text.push_str(&format!("{i},{}{i:05}\n", "x".repeat(80)));
    }
    write_file(dir, "long.csv", text)
}

fn long_value(i: usize) -> String {
    format!("{}{i:05}", "x".repeat(80))
}

#[test]
fn a_long_string_column_past_the_scan_cap_gets_its_minimum_and_maximum_from_the_data() {
    let dir = tempfile::tempdir().unwrap();
    let info = inspect_ok(&convert_with(
        &long_csv(dir.path(), 20_000),
        OutputFormat::Parquet,
        4_096,
    ));

    assert_eq!(info.stats_scope.source, StatsSource::Metadata);
    assert!(info.stats_scope.complete);
    assert_eq!(info.stats_scope.rows, 20_000);
    let i = &column(&info, "i").stats;
    assert_eq!(
        (i.min.as_deref(), i.max.as_deref()),
        (Some("0"), Some("19999"))
    );
    let s = &column(&info, "s").stats;
    assert_eq!(s.null_count, Some(0));
    assert_eq!(s.min, Some(long_value(0)));
    assert_eq!(s.max, Some(long_value(19_999)));
    let gaps = info.stats_scope.gaps.expect("the scope names the scan");
    assert_eq!(gaps.scanned, vec!["s".to_owned()]);
    assert!(gaps.left_out.is_empty());
}

#[test]
fn the_scope_json_names_the_scanned_column_and_keeps_its_other_keys() {
    let dir = tempfile::tempdir().unwrap();
    let info = inspect_ok(&convert_with(
        &long_csv(dir.path(), 9_000),
        OutputFormat::Parquet,
        4_096,
    ));
    let json = serde_json::to_value(&info.stats_scope).unwrap();
    assert_eq!(
        json,
        serde_json::json!({
            "source": "metadata",
            "rows": 9_000,
            "complete": true,
            "gaps": {"scanned": ["s"], "leftOut": []},
        })
    );
}

#[test]
fn a_file_with_exact_footer_statistics_has_no_gaps_key() {
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::from("i,s\n");
    for i in 0..9_000 {
        text.push_str(&format!("{i},{i:05}\n"));
    }
    let csv = write_file(dir.path(), "short.csv", text);
    let info = inspect_ok(&convert_with(&csv, OutputFormat::Parquet, 4_096));
    assert_eq!(info.stats_scope.source, StatsSource::Metadata);
    assert!(info.stats_scope.gaps.is_none());
    let json = serde_json::to_value(&info.stats_scope).unwrap();
    assert!(json.get("gaps").is_none());
}

#[test]
fn at_the_scan_cap_the_whole_file_is_scanned_and_one_row_more_is_answered_from_the_footer() {
    let dir = tempfile::tempdir().unwrap();
    let at = inspect_ok(&convert_with(
        &long_csv(dir.path(), 8_192),
        OutputFormat::Parquet,
        4_096,
    ));
    assert_eq!(at.stats_scope.source, StatsSource::Scan);
    assert!(at.stats_scope.gaps.is_none());
    assert_eq!(column(&at, "s").stats.max, Some(long_value(8_191)));

    let over = inspect_ok(&convert_with(
        &long_csv(dir.path(), 8_193),
        OutputFormat::Parquet,
        4_096,
    ));
    assert_eq!(over.stats_scope.source, StatsSource::Metadata);
    assert_eq!(column(&over, "s").stats.max, Some(long_value(8_192)));
    assert_eq!(column(&over, "i").stats.max.as_deref(), Some("8192"));
}
