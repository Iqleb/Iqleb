use super::support::*;
use crate::common;
use common::write_file;
use iqleb_core::{OutputFormat, StatsSource};
use std::path::{Path, PathBuf};

#[test]
fn a_truncated_string_statistic_is_scanned_not_dropped_or_shown_as_a_bound() {
    let dir = tempfile::tempdir().unwrap();
    let low = format!("{}a", "x".repeat(300));
    let high = format!("{}b", "x".repeat(300));
    let input = write_file(dir.path(), "long.csv", format!("s\n{low}\n{high}\n"));
    let csv = inspect_ok(&input);
    let parquet = convert_with(&input, OutputFormat::Parquet, 4_096);
    let info = inspect_ok(&parquet);

    assert_eq!(info.stats_scope.source, StatsSource::Scan);
    let s = &column(&info, "s").stats;
    assert!(s.min.is_some() && s.max.is_some());
    assert_eq!(s.min, column(&csv, "s").stats.min);
    assert_eq!(s.max, column(&csv, "s").stats.max);
}

fn id_and_text_csv(dir: &Path, rows: usize, long_from: usize) -> PathBuf {
    let mut text = String::from("id,s\n");
    for i in 0..rows {
        if i >= long_from {
            text.push_str(&format!("{i},{i:05}{}\n", "x".repeat(70)));
        } else {
            text.push_str(&format!("{i},{i:05}\n"));
        }
    }
    write_file(dir, "ids.csv", text)
}

#[test]
fn a_file_past_the_scan_cap_keeps_its_whole_file_footer_and_scans_the_inexact_string_column() {
    let dir = tempfile::tempdir().unwrap();
    let csv = id_and_text_csv(dir.path(), 12_000, 9_000);
    let info = inspect_ok(&convert_with(&csv, OutputFormat::Parquet, 4_096));

    assert_eq!(info.stats_scope.source, StatsSource::Metadata);
    assert!(info.stats_scope.complete);
    assert_eq!(info.stats_scope.rows, 12_000);
    let id = &column(&info, "id").stats;
    assert_eq!(id.null_count, Some(0));
    assert_eq!(
        (id.min.as_deref(), id.max.as_deref()),
        (Some("0"), Some("11999"))
    );
    let s = &column(&info, "s").stats;
    let longest = format!("11999{}", "x".repeat(70));
    assert_eq!(
        (s.null_count, s.min.as_deref(), s.max.as_deref()),
        (Some(0), Some("00000"), Some(longest.as_str()))
    );
    let gaps = info.stats_scope.gaps.as_ref().unwrap();
    assert_eq!(gaps.scanned, vec!["s".to_owned()]);
}

#[test]
fn a_file_within_the_scan_cap_is_scanned_whole_when_a_string_statistic_is_inexact() {
    let dir = tempfile::tempdir().unwrap();
    let csv = id_and_text_csv(dir.path(), 2_000, 0);
    let from_csv = inspect_ok(&csv);
    let info = inspect_ok(&convert_with(&csv, OutputFormat::Parquet, 1_024));

    assert_eq!(info.stats_scope.source, StatsSource::Scan);
    assert!(info.stats_scope.complete);
    assert_eq!(info.stats_scope.rows, 2_000);
    let s = &column(&info, "s").stats;
    assert!(s.min.is_some() && s.max.is_some());
    assert_eq!(s.min, column(&from_csv, "s").stats.min);
    assert_eq!(s.max, column(&from_csv, "s").stats.max);
    assert_eq!(column(&info, "id").stats.max.as_deref(), Some("1999"));
}
