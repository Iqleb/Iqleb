use crate::common;
use crate::common::options::options_for;
use crate::orc_support_files::{self, fixture_path, split_tail};

use arrow::array::{Int64Array, RecordBatch};
use arrow::datatypes::{DataType, Field, Schema};
use iqleb_core::{
    convert, verify_output, CsvOptions, DelimitedOutputOptions, IqlebError, OutputFormat,
};
use orc_rust::proto;
use orc_rust::ArrowWriterBuilder;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn write_orc(path: &Path, batches: &[&[i64]]) {
    let schema = Arc::new(Schema::new(vec![Field::new("id", DataType::Int64, false)]));
    let file = File::create(path).expect("create ORC fixture");
    let mut writer = ArrowWriterBuilder::new(file, schema.clone())
        .with_batch_size(300)
        .with_stripe_byte_size(1)
        .try_build()
        .expect("create ORC writer");
    for values in batches {
        let batch = RecordBatch::try_new(
            schema.clone(),
            vec![Arc::new(Int64Array::from(values.to_vec())) as _],
        )
        .expect("valid ORC test batch");
        writer.write(&batch).expect("write ORC batch");
    }
    writer.close().expect("close ORC fixture");
}

fn rewrite_footer(input: &Path, output: &Path, edit: impl FnOnce(&mut proto::Footer)) {
    let bytes = std::fs::read(input).expect("read ORC fixture");
    std::fs::write(output, orc_support_files::rewrite_footer(&bytes, edit))
        .expect("write ORC fixture");
}

fn footer_of(path: &Path) -> proto::Footer {
    split_tail(&std::fs::read(path).expect("read ORC fixture")).2
}

fn stripe_rows(footer: &proto::Footer) -> u64 {
    footer
        .stripes
        .iter()
        .map(|s| s.number_of_rows.unwrap_or_default())
        .sum()
}

fn damaged_footer_error(error: &IqlebError, path: &Path) {
    let text = error.to_string();
    assert_eq!(error.kind(), "invalid-data", "{text}");
    assert!(
        text.starts_with(&format!(
            "'{}' isn't valid \u{2014} expected ORC file: ",
            path.display()
        )),
        "{text}"
    );
    assert!(text.contains("footer"), "{text}");
    assert!(text.contains("300") && text.contains("44"), "{text}");
}

fn mismatched(dir: &Path) -> PathBuf {
    let whole = dir.join("whole.orc");
    let values: Vec<i64> = (0..300).collect();
    write_orc(&whole, &[&values]);
    let cut = dir.join("cut.orc");
    rewrite_footer(&whole, &cut, |footer| {
        assert_eq!(footer.number_of_rows, Some(300));
        footer.stripes[0].number_of_rows = Some(44);
    });
    cut
}

#[test]
fn stripes_that_hold_fewer_rows_than_the_footer_are_refused_by_convert() {
    let dir = tempfile::tempdir().unwrap();
    let cut = mismatched(dir.path());
    let output = dir.path().join("cut.csv");
    let error = convert(&cut, &output, &options_for(OutputFormat::Csv), |_| {}).unwrap_err();
    damaged_footer_error(&error, &cut);
    assert!(!output.exists());
}

#[test]
fn stripes_that_hold_fewer_rows_than_the_footer_are_refused_by_verify() {
    let dir = tempfile::tempdir().unwrap();
    let cut = mismatched(dir.path());
    let output = common::convert_to(&dir.path().join("whole.orc"), OutputFormat::Csv);
    let error = verify_output(
        &cut,
        &output,
        OutputFormat::Csv,
        300,
        None,
        &CsvOptions::default(),
        &DelimitedOutputOptions::default(),
    )
    .unwrap_err();
    damaged_footer_error(&error, &cut);
}

#[test]
fn stripes_that_hold_fewer_rows_than_the_footer_are_refused_by_inspect() {
    let dir = tempfile::tempdir().unwrap();
    let cut = mismatched(dir.path());
    let error = iqleb_core::inspect(&cut, None).unwrap_err();
    damaged_footer_error(&error, &cut);
}

#[test]
fn stripes_that_hold_more_rows_than_the_footer_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let whole = dir.path().join("whole.orc");
    write_orc(&whole, &[&[1, 2, 3]]);
    let wide = dir.path().join("wide.orc");
    rewrite_footer(&whole, &wide, |footer| footer.number_of_rows = Some(2));
    let error = iqleb_core::inspect(&wide, None).unwrap_err();
    assert_eq!(error.kind(), "invalid-data");
    let text = error.to_string();
    assert!(
        text.ends_with(
            "the row counts in the footer disagree: it declares 2 rows but its stripes hold 3"
        ),
        "{text}"
    );
}

#[test]
fn a_footer_without_a_file_level_row_count_is_not_refused() {
    let dir = tempfile::tempdir().unwrap();
    let whole = dir.path().join("whole.orc");
    write_orc(&whole, &[&[1, 2, 3]]);
    let bare = dir.path().join("bare.orc");
    rewrite_footer(&whole, &bare, |footer| footer.number_of_rows = None);
    iqleb_core::inspect(&bare, None).expect("a missing file-level count is accepted");
}

#[test]
fn files_whose_counts_agree_convert_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let multi = dir.path().join("multi.orc");
    write_orc(&multi, &[&[1, 2, 3], &[4, 5], &[6]]);
    let zero = dir.path().join("zero.orc");
    write_orc(&zero, &[]);
    let mut files = vec![(multi, Some(6)), (zero, Some(0))];
    for (folder, name) in [
        ("orc-decimals", "prices.orc"),
        ("orc-decimals", "wide.orc"),
        ("orc-timestamps", "nanoseconds.orc"),
        ("orc-timestamps", "pre1970_fraction.orc"),
        ("orc-type-changes", "multi-stripe.orc"),
        ("orc-type-changes", "nested-timestamps.orc"),
        ("orc-type-changes", "one-stripe.orc"),
        ("orc-type-changes", "utc-instant.orc"),
    ] {
        files.push((fixture_path(folder, name), None));
    }
    for (path, expected) in files {
        let footer = footer_of(&path);
        assert_eq!(
            footer.number_of_rows,
            Some(stripe_rows(&footer)),
            "{}",
            path.display()
        );
        if expected.is_some() {
            assert_eq!(footer.number_of_rows, expected);
        }
        let output = dir.path().join("out.csv");
        convert(&path, &output, &options_for(OutputFormat::Csv), |_| {})
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let _ = common::inspect(&path);
        let _ = std::fs::remove_file(&output);
    }
}

#[test]
fn a_stripe_without_a_row_count_holds_no_rows() {
    let dir = tempfile::tempdir().unwrap();
    let whole = dir.path().join("whole.orc");
    write_orc(&whole, &[&[1, 2, 3]]);
    let bare = dir.path().join("bare.orc");
    rewrite_footer(&whole, &bare, |footer| {
        footer.stripes[0].number_of_rows = None;
    });
    let error = iqleb_core::inspect(&bare, None).unwrap_err();
    assert_eq!(error.kind(), "invalid-data");
    let text = error.to_string();
    assert!(
        text.ends_with(
            "the row counts in the footer disagree: it declares 3 rows but its stripes hold 0"
        ),
        "{text}"
    );
}
