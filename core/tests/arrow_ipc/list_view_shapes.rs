use crate::common;
use crate::common::arrow_fixtures::{item, parquet_batch};
use crate::common::ipc_file::ipc_file;
use arrow::array::{
    Array, ArrayRef, BinaryArray, Date64Array, Int32Array, Int64Array, LargeListArray,
    LargeListViewArray, ListArray, ListViewArray, RecordBatch, StringArray, StructArray,
    TimestampNanosecondArray,
};
use arrow::buffer::{NullBuffer, OffsetBuffer, ScalarBuffer};
use arrow::compute::concat;
use arrow::datatypes::{DataType, Field};
use common::convert_to;
use iqleb_core::{convert, ConvertOptions, OutputFormat};
use std::path::Path;
use std::sync::Arc;

fn write_arrow(path: &Path, column: &str, array: ArrayRef) {
    let batch = RecordBatch::try_from_iter(vec![(column, array)]).unwrap();
    std::fs::write(path, ipc_file(&batch)).unwrap();
}

struct Views {
    offsets: Vec<i32>,
    sizes: Vec<i32>,
    valid: Vec<bool>,
}

fn views() -> Views {
    Views {
        offsets: vec![3, 0, 2, 0, 0, 1, 4],
        sizes: vec![2, 3, 3, 0, 0, 0, 1],
        valid: vec![true, true, true, true, false, true, true],
    }
}

fn nulls(valid: &[bool]) -> Option<NullBuffer> {
    Some(NullBuffer::from(valid.to_vec()))
}

fn as_view(v: &Views, values: ArrayRef, large: bool) -> ArrayRef {
    if large {
        Arc::new(LargeListViewArray::new(
            item(values.data_type().clone()),
            ScalarBuffer::from(v.offsets.iter().map(|&o| i64::from(o)).collect::<Vec<_>>()),
            ScalarBuffer::from(v.sizes.iter().map(|&o| i64::from(o)).collect::<Vec<_>>()),
            values,
            nulls(&v.valid),
        ))
    } else {
        Arc::new(ListViewArray::new(
            item(values.data_type().clone()),
            ScalarBuffer::from(v.offsets.clone()),
            ScalarBuffer::from(v.sizes.clone()),
            values,
            nulls(&v.valid),
        ))
    }
}

fn as_list(v: &Views, values: &ArrayRef, large: bool) -> ArrayRef {
    let slices: Vec<ArrayRef> = (0..v.offsets.len())
        .filter(|&i| v.valid[i])
        .map(|i| values.slice(v.offsets[i] as usize, v.sizes[i] as usize))
        .collect();
    let refs: Vec<&dyn Array> = slices.iter().map(|a| a.as_ref()).collect();
    let flat = concat(&refs).unwrap();
    let lengths = (0..v.offsets.len()).map(|i| if v.valid[i] { v.sizes[i] as usize } else { 0 });
    let field = item(values.data_type().clone());
    if large {
        Arc::new(LargeListArray::new(
            field,
            OffsetBuffer::from_lengths(lengths),
            flat,
            nulls(&v.valid),
        ))
    } else {
        Arc::new(ListArray::new(
            field,
            OffsetBuffer::from_lengths(lengths),
            flat,
            nulls(&v.valid),
        ))
    }
}

fn assert_reads_as_lists(name: &str, view: ArrayRef, list: ArrayRef) {
    let dir = tempfile::tempdir().unwrap();
    let from_view = dir.path().join(format!("{name}_view.arrow"));
    let from_list = dir.path().join(format!("{name}_list.arrow"));
    write_arrow(&from_view, "v", view);
    write_arrow(&from_list, "v", list);
    assert_eq!(
        parquet_batch(&convert_to(&from_view, OutputFormat::Parquet)),
        parquet_batch(&convert_to(&from_list, OutputFormat::Parquet)),
        "{name}"
    );
    let text =
        |path: &Path| std::fs::read_to_string(convert_to(path, OutputFormat::Jsonl)).unwrap();
    assert_eq!(text(&from_view), text(&from_list), "{name}");
}

fn every_item_kind() -> Vec<(&'static str, ArrayRef)> {
    let ints: ArrayRef = Arc::new(Int64Array::from(vec![10, 20, 30, 40, 50]));
    let texts: ArrayRef = Arc::new(StringArray::from(vec![
        Some("a"),
        None,
        Some("c"),
        Some("d"),
        Some("e"),
    ]));
    let blobs: ArrayRef = Arc::new(BinaryArray::from_vec(vec![b"x", b"yy", b"", b"zzz", b"w"]));
    let stamps: ArrayRef = Arc::new(TimestampNanosecondArray::from(vec![
        1, 2_000, 3_000_000, 4, 5,
    ]));
    let days: ArrayRef = Arc::new(Date64Array::from(vec![
        0,
        86_400_000,
        172_800_000,
        259_200_000,
        345_600_000,
    ]));
    let structs: ArrayRef = Arc::new(StructArray::from(vec![
        (
            Arc::new(Field::new("a", DataType::Int32, true)),
            Arc::new(Int32Array::from(vec![1, 2, 3, 4, 5])) as ArrayRef,
        ),
        (
            Arc::new(Field::new("b", DataType::Utf8, true)),
            Arc::new(StringArray::from(vec!["p", "q", "r", "s", "t"])) as ArrayRef,
        ),
    ]));
    vec![
        ("ints", ints),
        ("texts", texts),
        ("blobs", blobs),
        ("stamps", stamps),
        ("days", days),
        ("structs", structs),
    ]
}

#[test]
fn views_over_every_normalizable_item_kind_read_as_the_same_lists() {
    let v = views();
    for (name, values) in every_item_kind() {
        for large in [false, true] {
            assert_reads_as_lists(
                &format!("{name}_{large}"),
                as_view(&v, values.clone(), large),
                as_list(&v, &values, large),
            );
        }
    }
}

#[test]
fn a_view_of_views_reads_as_a_list_of_lists() {
    let inner_view = Views {
        offsets: vec![2, 0, 1, 0, 3],
        sizes: vec![2, 3, 0, 1, 2],
        valid: vec![true, true, true, false, true],
    };
    let ints: ArrayRef = Arc::new(Int64Array::from(vec![1, 2, 3, 4, 5]));
    let inner_lists = as_list(&inner_view, &ints, false);
    let inner_views = as_view(&inner_view, ints, false);
    let outer = Views {
        offsets: vec![1, 0, 3, 0],
        sizes: vec![3, 2, 2, 0],
        valid: vec![true, true, true, true],
    };
    assert_reads_as_lists(
        "nested",
        as_view(&outer, inner_views, false),
        as_list(&outer, &inner_lists, false),
    );
}

#[test]
fn a_sliced_view_reads_only_its_own_slots() {
    let v = views();
    let ints: ArrayRef = Arc::new(Int64Array::from(vec![1, 2, 3, 4, 5]));
    let view = as_view(&v, ints.clone(), false).slice(2, 4);
    let list = as_list(&v, &ints, false).slice(2, 4);
    assert_reads_as_lists("sliced", view, list);
}

#[test]
fn a_view_of_dictionary_items_stays_json_text_like_the_list() {
    use arrow::array::DictionaryArray;
    use arrow::datatypes::Int32Type;

    let v = views();
    let values: ArrayRef = Arc::new(DictionaryArray::<Int32Type>::from_iter([
        "a", "b", "a", "c", "b",
    ]));
    let dir = tempfile::tempdir().unwrap();
    let from_view = dir.path().join("view.arrow");
    let from_list = dir.path().join("list.arrow");
    write_arrow(&from_view, "v", as_view(&v, values.clone(), false));
    write_arrow(&from_list, "v", as_list(&v, &values, false));
    let text =
        |path: &Path| std::fs::read_to_string(convert_to(path, OutputFormat::Jsonl)).unwrap();
    assert_eq!(text(&from_view), text(&from_list));
}

fn patched(bytes: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    let hits: Vec<usize> = bytes
        .windows(from.len())
        .enumerate()
        .filter(|(_, w)| *w == from)
        .map(|(i, _)| i)
        .collect();
    assert_eq!(hits.len(), 1, "the patched bytes must be unique");
    let mut out = bytes.to_vec();
    out[hits[0]..hits[0] + to.len()].copy_from_slice(to);
    out
}

#[test]
fn a_view_pointing_past_its_values_is_refused_never_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("whole.arrow");
    let good = ListViewArray::new(
        item(DataType::Int64),
        ScalarBuffer::from(vec![0_i32, 1]),
        ScalarBuffer::from(vec![2_i32, 3]),
        Arc::new(Int64Array::from(vec![1, 2, 3, 4])),
        None,
    );
    write_arrow(&path, "v", Arc::new(good));
    let bytes = std::fs::read(&path).unwrap();
    let sizes_pattern = [2_i32.to_le_bytes(), 3_i32.to_le_bytes()].concat();
    for (label, damaged_sizes) in [
        ("past the end", [2, 100]),
        ("negative", [2, -1]),
        ("huge", [i32::MAX, i32::MAX]),
    ] {
        let damaged = patched(
            &bytes,
            &sizes_pattern,
            &damaged_sizes
                .iter()
                .flat_map(|n| n.to_le_bytes())
                .collect::<Vec<_>>(),
        );
        let broken = dir.path().join("broken.arrow");
        std::fs::write(&broken, damaged).unwrap();
        let out = dir.path().join("broken.parquet");
        let options = ConvertOptions {
            to: OutputFormat::Parquet,
            ..Default::default()
        };
        let err = convert(&broken, &out, &options, |_| {}).unwrap_err();
        assert!(
            ["invalid-data", "needs-memory"].contains(&err.kind()),
            "{label}: {} {err}",
            err.kind()
        );
        assert!(!out.exists(), "{label}");
        let err = iqleb_core::inspect(&broken, None).unwrap_err();
        assert!(
            ["invalid-data", "needs-memory"].contains(&err.kind()),
            "{label}: {} {err}",
            err.kind()
        );
    }
}

#[test]
fn slots_sharing_one_large_range_are_refused_as_needing_memory() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("amplified.arrow");
    let slots = 100_000;
    let values: ArrayRef = Arc::new(arrow::array::Int8Array::from(vec![0_i8; 1_000_000]));
    let view = ListViewArray::new(
        item(DataType::Int8),
        ScalarBuffer::from(vec![0_i32; slots]),
        ScalarBuffer::from(vec![1_000_000_i32; slots]),
        values,
        None,
    );
    write_arrow(
        &path,
        "v needs memory: a record batch decompresses é",
        Arc::new(view),
    );
    let out = dir.path().join("amplified.parquet");
    let options = ConvertOptions {
        to: OutputFormat::Parquet,
        ..Default::default()
    };
    let err = convert(&path, &out, &options, |_| {}).unwrap_err();
    assert_eq!(err.kind(), "needs-memory", "{err}");
    assert!(err.to_string().contains("list view column"), "{err}");
    assert!(!out.exists());
}

#[test]
fn trailing_bytes_after_a_view_file_give_the_result_the_list_file_gives() {
    let dir = tempfile::tempdir().unwrap();
    let v = views();
    let values: ArrayRef = Arc::new(Int64Array::from(vec![1, 2, 3, 4, 5]));
    let outcome = |name: &str, array: ArrayRef| {
        let path = dir.path().join(format!("{name}.arrow"));
        write_arrow(&path, "v", array);
        let mut bytes = std::fs::read(&path).unwrap();
        bytes.extend_from_slice(b"trailing");
        std::fs::write(&path, bytes).unwrap();
        let out = dir.path().join(format!("{name}.parquet"));
        let options = ConvertOptions {
            to: OutputFormat::Parquet,
            ..Default::default()
        };
        convert(&path, &out, &options, |_| {})
            .map(|_| ())
            .map_err(|e| e.kind())
    };
    assert_eq!(
        outcome("view", as_view(&v, values.clone(), false)),
        outcome("list", as_list(&v, &values, false))
    );
}

#[test]
fn a_view_of_fixed_size_lists_reads_as_a_list_of_lists() {
    use arrow::array::FixedSizeListArray;

    let v = views();
    let inner = FixedSizeListArray::new(
        item(DataType::Int64),
        2,
        Arc::new(Int64Array::from(vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10])),
        None,
    );
    let values: ArrayRef = Arc::new(inner);
    let list_values: ArrayRef = Arc::new(ListArray::new(
        item(DataType::Int64),
        OffsetBuffer::from_lengths([2; 5]),
        Arc::new(Int64Array::from(vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10])),
        None,
    ));
    for large in [false, true] {
        assert_reads_as_lists(
            &format!("fixed_{large}"),
            as_view(&v, values.clone(), large),
            as_list(&v, &list_values, large),
        );
    }
}

fn many_shared_range_columns(columns: usize) -> RecordBatch {
    let values: ArrayRef = Arc::new(arrow::array::Int8Array::from(vec![0_i8; 1_000_000]));
    let view: ArrayRef = Arc::new(ListViewArray::new(
        item(DataType::Int8),
        ScalarBuffer::from(vec![0_i32; 38]),
        ScalarBuffer::from(vec![1_000_000_i32; 38]),
        values,
        None,
    ));
    RecordBatch::try_from_iter((0..columns).map(|i| (format!("c{i}"), view.clone()))).unwrap()
}

#[test]
fn view_columns_that_are_each_under_the_limit_are_refused_together() {
    let dir = tempfile::tempdir().unwrap();
    for columns in [8, 16] {
        let path = dir.path().join(format!("many{columns}.arrow"));
        std::fs::write(&path, ipc_file(&many_shared_range_columns(columns))).unwrap();
        let out = dir.path().join(format!("many{columns}.parquet"));
        let options = ConvertOptions {
            to: OutputFormat::Parquet,
            ..Default::default()
        };
        let err = convert(&path, &out, &options, |_| {}).unwrap_err();
        assert_eq!(err.kind(), "needs-memory", "{columns}: {err}");
        assert!(!out.exists(), "{columns}");
        let err = iqleb_core::inspect(&path, None).unwrap_err();
        assert_eq!(err.kind(), "needs-memory", "{columns}: {err}");
    }
}
