use super::support::*;
use iqleb_core::{OutputFormat, StatsSource};
use std::path::{Path, PathBuf};

#[test]
fn parquet_answers_from_its_footer_for_the_whole_file() {
    let dir = tempfile::tempdir().unwrap();
    let input = wide_enough_csv(dir.path(), "big.csv", 30_000);
    let parquet = convert_with(&input, OutputFormat::Parquet, 4_096);
    let info = inspect_ok(&parquet);

    assert_eq!(info.stats_scope.source, StatsSource::Metadata);
    assert!(info.stats_scope.complete);
    assert_eq!(info.stats_scope.rows, 30_000);

    let id = &column(&info, "id").stats;
    assert_eq!(id.null_count, Some(0));
    assert_eq!(id.min.as_deref(), Some("0"));
    assert_eq!(
        id.max.as_deref(),
        Some("29999"),
        "the footer describes every row group, not the sampled one"
    );
    assert_eq!(
        id.distinct, None,
        "Parquet carries no distinct count, and a guess is worse than nothing"
    );

    let score = &column(&info, "score").stats;
    assert_eq!(
        score.null_count,
        Some(10_000),
        "every third row is null across the whole file"
    );
    let name = &column(&info, "name").stats;
    assert_eq!(name.min.as_deref(), Some("alpha"));
    assert_eq!(name.max.as_deref(), Some("gamma"));
}

#[test]
fn a_parquet_float_column_with_a_zero_minimum_reports_positive_zero() {
    use arrow::array::{Float32Array, Float64Array};
    let dir = tempfile::tempdir().unwrap();
    let f64_path = float_parquet(
        dir.path(),
        std::sync::Arc::new(Float64Array::from(vec![0.0, 1.5, 2.5])),
    );
    let f64_stats = column(&inspect_ok(&f64_path), "v").stats.clone();
    assert_eq!(f64_stats.min.as_deref(), Some("0.0"));
    assert_eq!(f64_stats.max.as_deref(), Some("2.5"));

    let f32_path = float_parquet(
        dir.path(),
        std::sync::Arc::new(Float32Array::from(vec![0.0, 1.5, 2.5])),
    );
    let f32_stats = column(&inspect_ok(&f32_path), "v").stats.clone();
    assert_eq!(f32_stats.min.as_deref(), Some("0.0"));
}

fn decimal_parquet_with_oversized_stats(dir: &Path) -> PathBuf {
    use arrow::array::Decimal128Array;
    let array = Decimal128Array::from(vec![150_i128, 225])
        .with_precision_and_scale(20, 2)
        .unwrap();
    let path = float_parquet(dir, std::sync::Arc::new(array));
    let raw = std::fs::read(&path).unwrap();
    let trailer = raw.len() - 8;
    let footer_len = u32::from_le_bytes(raw[trailer..trailer + 4].try_into().unwrap()) as usize;
    let footer_start = trailer - footer_len;
    let mut footer = raw[footer_start..trailer].to_vec();
    for last in [0x96u8, 0xe1] {
        let mut needle = vec![9u8];
        let mut value = [0u8; 9];
        value[8] = last;
        needle.extend_from_slice(&value);
        let mut replacement = vec![17u8];
        replacement.extend_from_slice(&[1u8; 17]);
        let mut replaced = 0;
        let mut at = 0;
        while let Some(found) = footer[at..]
            .windows(needle.len())
            .position(|window| window == needle.as_slice())
        {
            let start = at + found;
            footer.splice(start..start + needle.len(), replacement.clone());
            at = start + replacement.len();
            replaced += 1;
        }
        assert!(replaced > 0);
    }
    let mut out = raw[..footer_start].to_vec();
    out.extend_from_slice(&footer);
    out.extend_from_slice(&(footer.len() as u32).to_le_bytes());
    out.extend_from_slice(b"PAR1");
    let bad = dir.join("dec_bad_stats.parquet");
    std::fs::write(&bad, out).unwrap();
    bad
}

#[test]
fn a_decimal_column_with_oversized_footer_statistics_still_inspects() {
    let dir = tempfile::tempdir().unwrap();
    let path = decimal_parquet_with_oversized_stats(dir.path());
    let info = inspect_ok(&path);
    assert_eq!(info.stats_scope.source, StatsSource::Scan);
    assert_eq!(info.row_count, Some(2));
    assert_eq!(column(&info, "v").stats.min.as_deref(), Some("1.50"));
    assert_eq!(column(&info, "v").stats.max.as_deref(), Some("2.25"));
}

#[test]
fn a_parquet_duration_column_reports_its_extremes() {
    use arrow::array::DurationSecondArray;
    let dir = tempfile::tempdir().unwrap();
    let path = float_parquet(
        dir.path(),
        std::sync::Arc::new(DurationSecondArray::from(vec![1, 2, 10, 90])),
    );
    let stats = column(&inspect_ok(&path), "v").stats.clone();
    assert_eq!(stats.min.as_deref(), Some("PT1S"));
    assert_eq!(stats.max.as_deref(), Some("PT1M30S"));
}

type RowGroup = (Vec<Option<i64>>, Vec<Option<&'static str>>);

fn grouped_parquet(dir: &Path, name: &str, groups: &[RowGroup]) -> PathBuf {
    use arrow::array::{ArrayRef, Int64Array, StringArray};
    use arrow::datatypes::{DataType, Field, Schema};
    let schema = std::sync::Arc::new(Schema::new(vec![
        Field::new("i", DataType::Int64, true),
        Field::new("s", DataType::Utf8, true),
    ]));
    let path = dir.join(name);
    let mut writer = parquet::arrow::ArrowWriter::try_new(
        std::fs::File::create(&path).unwrap(),
        schema.clone(),
        None,
    )
    .unwrap();
    for (ints, strings) in groups {
        let columns: Vec<ArrayRef> = vec![
            std::sync::Arc::new(Int64Array::from(ints.clone())),
            std::sync::Arc::new(StringArray::from(strings.clone())),
        ];
        let batch = arrow::record_batch::RecordBatch::try_new(schema.clone(), columns).unwrap();
        writer.write(&batch).unwrap();
        writer.flush().unwrap();
    }
    writer.close().unwrap();
    path
}

#[test]
fn an_all_null_row_group_contributes_nothing_to_footer_extremes() {
    let dir = tempfile::tempdir().unwrap();
    let path = grouped_parquet(
        dir.path(),
        "with_null_group.parquet",
        &[
            (vec![Some(1), Some(2)], vec![Some("a"), Some("b")]),
            (vec![None, None], vec![None, None]),
            (vec![Some(10), Some(3)], vec![Some("z"), Some("c")]),
        ],
    );
    let info = inspect_ok(&path);

    assert_eq!(info.stats_scope.source, StatsSource::Metadata);
    let i = &column(&info, "i").stats;
    assert_eq!(i.null_count, Some(2));
    assert_eq!(
        (i.min.as_deref(), i.max.as_deref()),
        (Some("1"), Some("10"))
    );
    let s = &column(&info, "s").stats;
    assert_eq!((s.min.as_deref(), s.max.as_deref()), (Some("a"), Some("z")));
}

#[test]
fn a_column_that_is_null_in_every_row_group_keeps_blank_extremes() {
    let dir = tempfile::tempdir().unwrap();
    let path = grouped_parquet(
        dir.path(),
        "all_null.parquet",
        &[
            (vec![None, None], vec![Some("a"), Some("b")]),
            (vec![None], vec![Some("c")]),
        ],
    );
    let info = inspect_ok(&path);

    assert_eq!(info.stats_scope.source, StatsSource::Metadata);
    let i = &column(&info, "i").stats;
    assert_eq!(
        (i.null_count, i.min.as_deref(), i.max.as_deref()),
        (Some(3), None, None)
    );
    assert_eq!(column(&info, "s").stats.max.as_deref(), Some("c"));
}
