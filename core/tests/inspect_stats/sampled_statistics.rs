use super::support::*;
use crate::common;
use common::write_file;
use iqleb_core::{OutputFormat, StatsSource};

const BATCH_SIZE: u64 = 8192;

#[test]
fn a_small_csv_reports_exact_statistics_for_every_column() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "in.csv",
        "id,name,score\n1,Amina,87.5\n2,Omar,\n3,Amina,63.25\n",
    );
    let info = inspect_ok(&input);

    assert_eq!(info.stats_scope.source, StatsSource::Scan);
    assert_eq!(info.stats_scope.rows, 3);
    assert!(
        info.stats_scope.complete,
        "a three-row file is read to the end, so its statistics are the file's"
    );

    let id = &column(&info, "id").stats;
    assert_eq!(id.null_count, Some(0));
    assert_eq!(id.min.as_deref(), Some("1"));
    assert_eq!(id.max.as_deref(), Some("3"));
    assert_eq!(id.distinct, Some(3));
    assert!(id.distinct_exact);

    let name = &column(&info, "name").stats;
    assert_eq!(name.distinct, Some(2), "Amina repeats");
    assert_eq!(name.min.as_deref(), Some("Amina"));
    assert_eq!(name.max.as_deref(), Some("Omar"));

    let score = &column(&info, "score").stats;
    assert_eq!(score.null_count, Some(1), "the empty cell is a null");
    assert_eq!(score.min.as_deref(), Some("63.25"));
    assert_eq!(score.max.as_deref(), Some("87.5"));
    assert_eq!(
        score.distinct,
        Some(2),
        "the null is not a distinct value of its own"
    );
}

#[test]
fn dates_and_timestamps_are_spelled_the_way_the_sample_spells_them() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "when.csv",
        "day,moment\n2024-01-15,2024-01-15T08:30:00\n2023-12-31,2023-12-31T23:59:59\n",
    );
    let info = inspect_ok(&input);
    let day = &column(&info, "day").stats;
    assert_eq!(day.min.as_deref(), Some("2023-12-31"));
    assert_eq!(day.max.as_deref(), Some("2024-01-15"));
    assert!(
        info.sample
            .iter()
            .any(|row| row[0].as_deref() == day.max.as_deref()),
        "the maximum should appear verbatim in the sample: {:?}",
        info.sample
    );
    let moment = &column(&info, "moment").stats;
    assert!(
        moment
            .min
            .as_deref()
            .is_some_and(|m| m.starts_with("2023-12-31T")),
        "timestamp minimum: {:?}",
        moment.min
    );
}

#[test]
fn a_file_past_the_read_bound_says_its_statistics_are_partial() {
    let dir = tempfile::tempdir().unwrap();
    let input = wide_enough_csv(dir.path(), "big.csv", 30_000);
    let info = inspect_ok(&input);

    assert_eq!(info.row_count, None, "a large CSV is still not counted");
    assert_eq!(info.stats_scope.source, StatsSource::Scan);
    assert!(
        !info.stats_scope.complete,
        "the file was not read to the end, so the numbers are not the file's"
    );
    assert_eq!(
        info.stats_scope.rows,
        2 * BATCH_SIZE,
        "an inspection must still stop after the sample batch and its probe"
    );

    let id = &column(&info, "id").stats;
    assert_eq!(id.min.as_deref(), Some("0"));
    assert_eq!(
        id.max.as_deref(),
        Some("16383"),
        "the extremes describe the rows read, not the rows in the file"
    );
    assert!(
        !id.distinct_exact,
        "16,384 unique ids overrun the per-column distinct cap"
    );
    let name = &column(&info, "name").stats;
    assert_eq!(name.distinct, Some(3));
    assert!(name.distinct_exact, "three labels stay well under the cap");
}

#[test]
fn a_csv_that_ends_inside_the_probe_batch_is_counted_and_fully_scanned() {
    let dir = tempfile::tempdir().unwrap();
    for rows in [8_193_u64, 10_000, 16_384] {
        let input = wide_enough_csv(dir.path(), &format!("rows_{rows}.csv"), rows as usize);
        let info = inspect_ok(&input);

        assert_eq!(info.row_count, Some(rows), "{rows} rows should be counted");
        assert_eq!(info.stats_scope.source, StatsSource::Scan);
        assert_eq!(info.stats_scope.rows, rows);
        assert!(info.stats_scope.complete, "{rows} rows were all read");
    }
}

#[test]
fn a_jsonl_file_that_ends_inside_the_probe_batch_is_counted_and_fully_scanned() {
    let dir = tempfile::tempdir().unwrap();
    let text: String = (0..10_000)
        .map(|i| format!("{{\"id\":{i},\"name\":\"name{i}\"}}\n"))
        .collect();
    let input = write_file(dir.path(), "rows_10000.jsonl", text);
    let info = inspect_ok(&input);

    assert_eq!(info.row_count, Some(10_000));
    assert_eq!(info.stats_scope.rows, 10_000);
    assert!(info.stats_scope.complete);
}

#[test]
fn a_csv_one_row_past_the_probe_batch_stays_partial() {
    let dir = tempfile::tempdir().unwrap();
    let input = wide_enough_csv(dir.path(), "rows_16385.csv", 16_385);
    let info = inspect_ok(&input);

    assert_eq!(info.row_count, None);
    assert_eq!(info.stats_scope.rows, 2 * BATCH_SIZE);
    assert!(!info.stats_scope.complete);
}

#[test]
fn arrow_and_excel_outputs_report_statistics_too() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "in.csv", "id,name\n1,alice\n2,bob\n3,carol\n");
    for to in [OutputFormat::Arrow, OutputFormat::Xlsx] {
        let out = convert_with(&input, to, 1_024);
        let info = inspect_ok(&out);
        assert_eq!(
            info.stats_scope.source,
            StatsSource::Scan,
            "{to:?} has no statistics of its own to read"
        );
        assert!(
            info.stats_scope.complete,
            "{to:?}: a three-row file is read in full"
        );
        let id = &column(&info, "id").stats;
        assert_eq!(id.null_count, Some(0), "{to:?} null count");
        assert_eq!(id.min.as_deref(), Some("1"), "{to:?} minimum");
        assert_eq!(id.max.as_deref(), Some("3"), "{to:?} maximum");
        assert_eq!(id.distinct, Some(3), "{to:?} distinct");
    }
}

#[test]
fn a_nested_column_reports_what_it_can_and_no_more() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "nested.json",
        r#"[{"id":1,"tags":["a","b"]},{"id":2,"tags":null}]"#,
    );
    let info = inspect_ok(&input);
    let tags = &column(&info, "tags").stats;
    assert_eq!(
        tags.null_count,
        Some(1),
        "nulls are countable for any column"
    );
    assert_eq!(tags.min, None, "a list has no scalar ordering to report");
    assert_eq!(tags.max, None);
    assert_eq!(tags.distinct, None);
    assert!(!tags.distinct_exact);
    assert_eq!(column(&info, "id").stats.distinct, Some(2));
}

#[test]
fn an_all_null_column_reports_nulls_rather_than_a_made_up_range() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "empty.csv", "a,b\n1,\n2,\n");
    let info = inspect_ok(&input);
    let b = &column(&info, "b").stats;
    assert_eq!(b.null_count, Some(2));
    assert_eq!(b.min, None);
    assert_eq!(b.max, None);
    assert_eq!(b.distinct, Some(0));
}
