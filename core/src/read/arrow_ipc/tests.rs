use arrow::array::{ArrayRef, DictionaryArray, Int32Array, RecordBatch, StringArray};
use arrow::datatypes::Int32Type;
use arrow::datatypes::{DataType, Field, IntervalUnit, Schema, TimeUnit, UnionFields, UnionMode};
use arrow::error::ArrowError;
use arrow::ipc::writer::{DictionaryHandling, FileWriter, IpcWriteOptions};
use arrow::ipc::{root_as_footer, root_as_message, CompressionType};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use super::deltas::{
    dictionary_layouts, flat, rate, DeltaCopies, Layout, Message, Node, BUFFER_PADDING,
    COPY_COST_DEN, COPY_COST_NUM, DELTA_COPY_LIMIT, DELTA_FIXED, DELTA_FIXED_PER_ID,
    DELTA_WORK_LIMIT, ENTRY_ALLOWANCE, ENTRY_STEP, UNKNOWN_NODE, VIEW_BUFFER,
};
use super::errors::{
    library_refusal, panic_refusal, DAMAGED_COLUMN, DAMAGED_CONTENT, DAMAGED_TYPE,
};
use super::footer::{check_batch, preflight};
use super::normalize::{normalize_batch, plan_for, Normalize};
use crate::IqlebError;

fn nested_list_type_at_depth(depth: u32) -> DataType {
    let mut dt = DataType::Int64;
    for _ in 0..depth {
        dt = DataType::List(Arc::new(Field::new("item", dt, true)));
    }
    dt
}

#[test]
fn a_named_type_is_unsupported_and_an_undefined_type_is_damaged() {
    let path = Path::new("m.arrow");
    let named = panic_refusal(path, "not implemented: Type Tensor not supported").to_string();
    assert!(
        named.ends_with("a column has the Arrow type Tensor, which Iqleb does not read"),
        "{named}"
    );
    let other = panic_refusal(path, "assertion failed: prefix.is_empty()").to_string();
    assert!(other.ends_with(DAMAGED_CONTENT), "{other}");
    let utf8 = library_refusal(
        path,
        ArrowError::InvalidArgumentError("Invalid UTF8 sequence at string index 3".to_string()),
    )
    .to_string();
    assert!(utf8.ends_with(DAMAGED_COLUMN), "{utf8}");
    assert!(!utf8.contains("Invalid UTF8"), "{utf8}");
    for text in [
        "not implemented: Type <UNKNOWN 14> not supported",
        "not implemented: Type NONE not supported",
        "Int type with bit width of 65 and signed of true not supported",
        "FloatingPoint type with precision of <UNKNOWN 3> not supported",
    ] {
        let damaged = panic_refusal(path, text).to_string();
        assert!(damaged.ends_with(DAMAGED_TYPE), "{damaged}");
    }
}

#[test]
fn normalize_batch_error_preserves_source_path() {
    let path = Path::new("fixture.arrow");
    let schema = Arc::new(Schema::new(vec![
        Field::new("a", DataType::Int64, true),
        Field::new("b", DataType::Int64, true),
    ]));
    let batch = RecordBatch::try_from_iter(vec![(
        "a",
        Arc::new(arrow::array::Int64Array::from(vec![1])) as ArrayRef,
    )])
    .unwrap();
    let err = normalize_batch(path, &schema, &[Normalize::Keep], false, batch).unwrap_err();

    match &err {
        IqlebError::ReadFailed { path: err_path, .. } => {
            assert_eq!(err_path, &path.display().to_string());
            assert!(err.to_string().contains(&path.display().to_string()));
        }
        other => panic!("expected ReadFailed, got {other:?}"),
    }
}

fn union_of_int_and_text() -> DataType {
    DataType::Union(
        arrow::datatypes::UnionFields::try_new(
            vec![0_i8, 1],
            vec![
                Field::new("i", DataType::Int64, true),
                Field::new("s", DataType::Utf8, true),
            ],
        )
        .unwrap(),
        arrow::datatypes::UnionMode::Sparse,
    )
}

#[test]
fn a_union_anywhere_inside_a_nested_column_is_refused_by_the_column_name() {
    let decimal = Field::new("amount", DataType::Decimal128(10, 2), true);
    let union = Field::new("u", union_of_int_and_text(), true);
    for dt in [
        DataType::Struct(vec![union.clone(), decimal.clone()].into()),
        DataType::Struct(vec![decimal.clone(), union.clone()].into()),
        DataType::List(Arc::new(union.clone())),
        DataType::Struct(
            vec![
                decimal.clone(),
                Field::new("lv", DataType::ListView(Arc::new(union.clone())), true),
            ]
            .into(),
        ),
        DataType::Struct(
            vec![
                decimal.clone(),
                Field::new_dictionary("d", DataType::Int32, union_of_int_and_text(), true),
            ]
            .into(),
        ),
        DataType::Struct(
            vec![
                decimal.clone(),
                Field::new(
                    "r",
                    DataType::RunEndEncoded(
                        Arc::new(Field::new("run_ends", DataType::Int32, false)),
                        Arc::new(union.clone()),
                    ),
                    true,
                ),
            ]
            .into(),
        ),
        DataType::Map(
            Arc::new(Field::new(
                "entries",
                DataType::Struct(
                    vec![Field::new("key", DataType::Utf8, false), union.clone()].into(),
                ),
                false,
            )),
            false,
        ),
    ] {
        let err = plan_for(&Field::new("payload", dt.clone(), true))
            .err()
            .unwrap_or_else(|| panic!("{dt} was planned"));
        assert_eq!(err.kind(), "unsupported-arrow-column", "{dt}: {err}");
        assert!(err.to_string().contains("'payload'"), "{dt}: {err}");
    }
}

#[test]
fn a_column_past_the_ceiling_is_refused_even_after_a_leaf_that_falls_back() {
    let decimal = Field::new("amount", DataType::Decimal128(10, 2), true);
    let deep = Field::new(
        "deep",
        nested_list_type_at_depth(crate::nested::MAX_NESTED_DEPTH + 4),
        true,
    );
    for dt in [
        DataType::Struct(vec![decimal.clone(), deep.clone()].into()),
        DataType::Struct(
            vec![
                decimal.clone(),
                Field::new("lv", DataType::ListView(Arc::new(deep.clone())), true),
            ]
            .into(),
        ),
        DataType::Map(
            Arc::new(Field::new(
                "entries",
                DataType::Struct(vec![decimal.clone(), deep.clone()].into()),
                false,
            )),
            false,
        ),
    ] {
        let err = plan_for(&Field::new("payload", dt.clone(), true))
            .err()
            .unwrap_or_else(|| panic!("{dt} was planned"));
        assert_eq!(err.kind(), "schema-too-deep", "{dt}: {err}");
    }
}

#[test]
fn an_operating_system_read_error_stays_a_read_failure() {
    let os = ArrowError::IoError("disk".into(), std::io::Error::from_raw_os_error(5));
    assert_eq!(
        library_refusal(Path::new("m.arrow"), os).kind(),
        "read-failed"
    );
    let short = ArrowError::IoError("cut".into(), std::io::ErrorKind::UnexpectedEof.into());
    assert_eq!(
        library_refusal(Path::new("m.arrow"), short).kind(),
        "invalid-data"
    );
}

fn copies(layouts: &[(i64, Layout)]) -> DeltaCopies {
    DeltaCopies::new(layouts.iter().cloned().collect())
}

fn plain(id: i64, is_delta: bool, bytes: u64, nodes: &[u64], buffers: u64) -> Message {
    Message {
        id,
        is_delta,
        bytes,
        copied: bytes,
        buffers,
        nodes: nodes.to_vec(),
    }
}

fn bytes_only(id: i64, is_delta: bool, bytes: u64) -> Message {
    plain(id, is_delta, bytes, &[], 0)
}

fn one_node(node: Node) -> Layout {
    Layout {
        nodes: vec![node],
        views: false,
        backed: true,
    }
}

fn delta_work(layout: &Layout, entries: u64) -> u64 {
    let mut chain = copies(&[(1, layout.clone())]);
    chain.charge(plain(1, true, 0, &[entries], 0)).unwrap();
    chain.work()
}

fn first_work(ids: u64) -> u64 {
    (DELTA_FIXED + DELTA_FIXED_PER_ID * ids) * 4
}

fn copy_work(bytes: u64, share: u64) -> u64 {
    bytes * share * COPY_COST_NUM / COPY_COST_DEN
}

fn refused_by_work(over: u64) -> u64 {
    DELTA_COPY_LIMIT + over * DELTA_COPY_LIMIT / DELTA_WORK_LIMIT
}

#[test]
fn delta_copies_are_refused_one_byte_above_the_limit_and_not_at_it() {
    let budget = DELTA_WORK_LIMIT - first_work(0);
    let mut at_limit = budget * COPY_COST_DEN / (4 * COPY_COST_NUM);
    while copy_work(at_limit + 1, 4) <= budget {
        at_limit += 1;
    }
    while copy_work(at_limit, 4) > budget {
        at_limit -= 1;
    }
    assert_eq!(copies(&[]).charge(bytes_only(1, true, at_limit)), Ok(()));
    let over = copy_work(at_limit + 1, 4) - budget;
    assert_eq!(
        copies(&[]).charge(bytes_only(1, true, at_limit + 1)),
        Err(refused_by_work(over))
    );
}

#[test]
fn each_delta_copies_everything_held_so_far() {
    let mut copies = copies(&[]);
    let step = DELTA_WORK_LIMIT * COPY_COST_DEN / (4 * COPY_COST_NUM) / 5;
    assert_eq!(copies.charge(bytes_only(1, true, step)), Ok(()));
    assert_eq!(copies.charge(bytes_only(1, true, step)), Ok(()));
    assert!(copies.charge(bytes_only(1, true, step)).is_err());
}

#[test]
fn a_replacement_dictionary_copies_nothing_and_restarts_the_chain() {
    let mut copies = copies(&[]);
    let size = DELTA_WORK_LIMIT * COPY_COST_DEN / (4 * COPY_COST_NUM);
    for _ in 0..100 {
        assert_eq!(copies.charge(bytes_only(1, false, size)), Ok(()));
    }
    assert_eq!(copies.charge(bytes_only(1, false, 1)), Ok(()));
    assert_eq!(copies.charge(bytes_only(1, true, size / 10 * 9)), Ok(()));
    assert!(copies.charge(bytes_only(1, true, size / 5)).is_err());
}

#[test]
fn dictionary_ids_are_held_separately_and_their_work_is_added_up() {
    let mut copies = copies(&[]);
    let size = DELTA_WORK_LIMIT * COPY_COST_DEN / (4 * COPY_COST_NUM);
    assert_eq!(copies.charge(bytes_only(1, true, size / 20 * 9)), Ok(()));
    assert_eq!(copies.charge(bytes_only(2, true, size / 20 * 9)), Ok(()));
    assert!(copies.charge(bytes_only(3, true, size / 5)).is_err());
}

#[test]
fn copied_bytes_count_one_share_more_per_mebibyte_held_up_to_four() {
    let first_refused = |bytes: u64| {
        let mut copies = copies(&[]);
        (0u64..)
            .find(|id| copies.charge(bytes_only(*id as i64, true, bytes)).is_err())
            .unwrap()
    };
    let mib = 1024 * 1024;
    for (bytes, share) in [
        (mib - 1, 1),
        (2 * mib - 1, 2),
        (3 * mib - 1, 3),
        (3 * mib, 4),
        (9 * mib, 4),
    ] {
        let each = first_work(0) + copy_work(bytes, share);
        assert_eq!(first_refused(bytes), DELTA_WORK_LIMIT / each);
    }
}

#[test]
fn entry_work_is_refused_one_entry_above_the_limit_and_not_at_it() {
    let layout = one_node(flat(10));
    let at_limit = (DELTA_WORK_LIMIT - first_work(1)) / 40;
    assert_eq!(
        copies(&[(1, layout.clone())]).charge(plain(1, true, 0, &[at_limit], 0)),
        Ok(())
    );
    assert_eq!(
        copies(&[(1, layout)]).charge(plain(1, true, 0, &[at_limit + 1], 0)),
        Err(refused_by_work(
            40 - (DELTA_WORK_LIMIT - first_work(1)) % 40
        ))
    );
}

#[test]
fn each_delta_works_over_every_entry_held_so_far() {
    let layout = one_node(flat(10));
    let step = DELTA_WORK_LIMIT / 40 / 7;
    let mut copies = copies(&[(1, layout)]);
    for _ in 0..3 {
        assert_eq!(copies.charge(plain(1, true, 0, &[step], 0)), Ok(()));
    }
    assert!(copies.charge(plain(1, true, 0, &[step], 0)).is_err());
}

#[test]
fn work_is_added_up_across_dictionary_ids() {
    let layout = one_node(flat(10));
    let half = DELTA_WORK_LIMIT / 40 / 2;
    let mut copies = copies(&[(1, layout.clone()), (2, layout)]);
    assert_eq!(copies.charge(plain(1, true, 0, &[half], 0)), Ok(()));
    assert!(copies.charge(plain(2, true, 0, &[half], 0)).is_err());
}

#[test]
fn entries_below_the_step_cost_the_low_rate_and_from_it_the_high_rate() {
    let layout = one_node(rate(8, 40));
    let charge = |entries: u64| delta_work(&layout, entries);
    assert_eq!(charge(ENTRY_STEP - 1), first_work(1) + (ENTRY_STEP - 1) * 8);
    assert_eq!(charge(ENTRY_STEP), first_work(1) + ENTRY_STEP * 40);
    assert_eq!(ENTRY_STEP, 200_000);
}

#[test]
fn a_node_step_overrides_the_default_step() {
    let layout = one_node(Node {
        step: 1000,
        ..rate(8, 40)
    });
    let charge = |entries: u64| delta_work(&layout, entries);
    assert_eq!(charge(999), first_work(1) + 999 * 8);
    assert_eq!(charge(1000), first_work(1) + 1000 * 40);
}

#[test]
fn the_copy_share_follows_the_bytes_held_not_the_bytes_charged_for_copying() {
    let mut message = plain(1, true, 3 * 1024 * 1024, &[], 0);
    message.copied = 1000;
    let mut chain = copies(&[]);
    chain.charge(message).unwrap();
    assert_eq!(chain.work(), first_work(0) + copy_work(1000, 4));
}

#[test]
fn an_unknown_dictionary_or_node_is_charged_the_slowest_weight() {
    let entries = (DELTA_WORK_LIMIT - first_work(0)) / (UNKNOWN_NODE * 4);
    assert_eq!(copies(&[]).charge(plain(1, true, 0, &[entries], 0)), Ok(()));
    assert!(copies(&[])
        .charge(plain(1, true, 0, &[entries + 1], 0))
        .is_err());
    let layout = one_node(flat(1));
    let entries = (DELTA_WORK_LIMIT - first_work(1)) / (UNKNOWN_NODE * 4);
    assert_eq!(
        copies(&[(1, layout.clone())]).charge(plain(1, true, 0, &[0, entries], 0)),
        Ok(())
    );
    assert!(copies(&[(1, layout)])
        .charge(plain(1, true, 0, &[0, entries + 1], 0))
        .is_err());
}

#[test]
fn view_buffers_are_charged_only_for_dictionaries_of_views() {
    let views = Layout {
        nodes: vec![flat(0)],
        views: true,
        backed: true,
    };
    let held = (DELTA_WORK_LIMIT - first_work(1)) / (VIEW_BUFFER * 4);
    assert_eq!(
        copies(&[(1, views.clone())]).charge(plain(1, true, 0, &[0], held)),
        Ok(())
    );
    assert!(copies(&[(1, views)])
        .charge(plain(1, true, 0, &[0], held + 1))
        .is_err());
    let others = one_node(flat(0));
    assert_eq!(
        copies(&[(1, others)]).charge(plain(1, true, 0, &[0], held * 2)),
        Ok(())
    );
}

#[test]
fn a_replacement_dictionary_restarts_the_held_entries_but_not_the_work_done() {
    let layout = one_node(flat(10));
    let unit = DELTA_WORK_LIMIT / 40 / 20;
    let mut copies = copies(&[(1, layout)]);
    assert_eq!(copies.charge(plain(1, false, 0, &[12 * unit], 0)), Ok(()));
    assert_eq!(copies.charge(plain(1, true, 0, &[1], 0)), Ok(()));
    assert_eq!(copies.charge(plain(1, false, 0, &[1], 0)), Ok(()));
    assert_eq!(copies.charge(plain(1, true, 0, &[1], 0)), Ok(()));
    assert!(copies.charge(plain(1, true, 0, &[9 * unit], 0)).is_err());
}

pub(super) fn footer_bytes(file: &[u8]) -> &[u8] {
    let tail = file.len() - 10;
    let length = i32::from_le_bytes(file[tail..tail + 4].try_into().unwrap()) as usize;
    &file[tail - length..tail]
}

pub(super) fn delta_options() -> IpcWriteOptions {
    IpcWriteOptions::default().with_dictionary_handling(DictionaryHandling::Delta)
}

pub(super) fn dictionary_chain(
    all: &ArrayRef,
    step: usize,
    columns: usize,
    key: fn(usize) -> usize,
    options: IpcWriteOptions,
) -> Vec<u8> {
    let kind = DataType::Dictionary(Box::new(DataType::Int32), Box::new(all.data_type().clone()));
    let fields: Vec<Field> = (0..columns)
        .map(|column| Field::new(format!("c{column}"), kind.clone(), false))
        .collect();
    let schema = Arc::new(Schema::new(fields));
    let mut out = Vec::new();
    let mut writer = FileWriter::try_new_with_options(&mut out, &schema, options).unwrap();
    for entries in (step..=all.len()).step_by(step) {
        let column = |_| -> ArrayRef {
            let keys = Int32Array::from(vec![key(entries) as i32]);
            let values = all.slice(0, entries);
            Arc::new(DictionaryArray::<Int32Type>::try_new(keys, values).unwrap())
        };
        let record = RecordBatch::try_new(schema.clone(), (0..columns).map(column).collect());
        writer.write(&record.unwrap()).unwrap();
    }
    writer.finish().unwrap();
    drop(writer);
    out
}

fn dictionary_footer(values: DataType) -> Vec<u8> {
    let kind = DataType::Dictionary(Box::new(DataType::Int32), Box::new(values));
    let schema = Arc::new(Schema::new(vec![Field::new("c", kind, false)]));
    let mut out = Vec::new();
    FileWriter::try_new(&mut out, &schema)
        .unwrap()
        .finish()
        .unwrap();
    footer_bytes(&out).to_vec()
}

fn layout_of_footer(bytes: &[u8]) -> HashMap<i64, Layout> {
    let footer = root_as_footer(bytes).unwrap();
    dictionary_layouts(footer.schema().unwrap().fields().unwrap())
}

fn layout_of(values: DataType) -> Layout {
    let layouts = layout_of_footer(&dictionary_footer(values));
    assert_eq!(layouts.len(), 1);
    layouts.into_values().next().unwrap()
}

fn topped(node: Node, top: u64) -> Node {
    Node { top, ..node }
}

fn nodes_of(values: DataType) -> Vec<Node> {
    layout_of(values).nodes
}

fn field(name: &str, data_type: DataType) -> Field {
    Field::new(name, data_type, true)
}

#[test]
fn the_nodes_of_a_dictionary_come_from_its_value_type() {
    let cases = [
        (DataType::Utf8, topped(rate(3, 13), 26)),
        (DataType::Binary, topped(rate(3, 13), 26)),
        (DataType::LargeUtf8, topped(rate(14, 17), 68)),
        (DataType::LargeBinary, topped(rate(14, 17), 68)),
        (DataType::Int8, topped(rate(5, 8), 56)),
        (DataType::UInt8, topped(rate(5, 8), 56)),
        (DataType::Int16, topped(rate(6, 10), 56)),
        (DataType::UInt16, topped(rate(6, 10), 56)),
        (DataType::Int32, topped(rate(5, 13), 60)),
        (DataType::UInt32, topped(rate(5, 13), 60)),
        (DataType::Int64, topped(rate(3, 13), 22)),
        (DataType::UInt64, topped(rate(3, 13), 22)),
        (DataType::Float16, topped(rate(14, 18), 56)),
        (DataType::Float32, topped(rate(5, 13), 56)),
        (DataType::Float64, topped(rate(3, 13), 22)),
        (
            DataType::Boolean,
            Node {
                den: 4,
                ..topped(rate(1, 1), 2)
            },
        ),
        (DataType::Null, flat(1)),
        (DataType::Date32, topped(rate(2, 6), 8)),
        (DataType::Date64, topped(rate(29, 40), 52)),
        (DataType::Time32(TimeUnit::Second), flat(130)),
        (DataType::Time64(TimeUnit::Microsecond), flat(210)),
        (
            DataType::Timestamp(TimeUnit::Microsecond, None),
            topped(rate(3, 13), 22),
        ),
        (
            DataType::Duration(TimeUnit::Microsecond),
            topped(rate(3, 13), 22),
        ),
        (
            DataType::Interval(IntervalUnit::MonthDayNano),
            topped(rate(7, 28), 42),
        ),
        (DataType::Decimal128(20, 0), flat(115)),
        (DataType::Decimal256(40, 0), flat(260)),
        (DataType::FixedSizeBinary(1), topped(rate(58, 59), 86)),
        (
            DataType::FixedSizeBinary(16),
            Node {
                cliff: 2_097_152,
                ..topped(rate(64, 83), 182)
            },
        ),
        (
            DataType::FixedSizeBinary(1000),
            Node {
                cliff: 192_841,
                ..topped(rate(127, 336), 1193)
            },
        ),
    ];
    for (values, node) in cases {
        assert_eq!(nodes_of(values.clone()), [node], "{values:?}");
    }
}

#[test]
fn views_and_nested_types_are_weighed_node_by_node() {
    let views = layout_of(DataType::Utf8View);
    assert_eq!(views.nodes, [topped(rate(76, 76), 152)]);
    assert!(views.views);
    assert!(layout_of(DataType::BinaryView).views);
    assert!(!layout_of(DataType::Utf8).views);
    let list = DataType::List(Arc::new(field("item", DataType::Int8)));
    assert_eq!(
        nodes_of(list),
        [topped(rate(18, 18), 22), topped(rate(5, 8), 56)]
    );
    let list_of_views = DataType::List(Arc::new(field("item", DataType::Utf8View)));
    assert!(layout_of(list_of_views).views);
    let entries = DataType::Struct(
        vec![
            field("keys", DataType::Int8),
            field("values", DataType::Int8),
        ]
        .into(),
    );
    let map = DataType::Map(Arc::new(Field::new("entries", entries, false)), false);
    assert_eq!(
        nodes_of(map),
        [
            rate(26, 26),
            rate(2, 2),
            topped(rate(5, 8), 56),
            topped(rate(5, 8), 56)
        ]
    );
    let record = DataType::Struct(
        (0..4)
            .map(|n| field(&format!("f{n}"), DataType::Int8))
            .collect(),
    );
    let mut expected = vec![rate(2, 2)];
    expected.extend([topped(rate(5, 13), 52); 4]);
    assert_eq!(nodes_of(record), expected);
    let wide = DataType::Struct(
        (0..8)
            .map(|n| field(&format!("f{n}"), DataType::Int8))
            .collect(),
    );
    let child = Node {
        step: 100_000,
        ..topped(rate(5, 26), 52)
    };
    let mut expected = vec![rate(2, 2)];
    expected.extend([child; 8]);
    assert_eq!(nodes_of(wide), expected);
    let doubles =
        DataType::Struct(vec![field("a", DataType::Int32), field("b", DataType::Utf8)].into());
    assert_eq!(
        nodes_of(doubles),
        [rate(2, 2), topped(rate(5, 10), 30), topped(rate(5, 10), 26)]
    );
    let empty = DataType::Struct(Vec::<Field>::new().into());
    assert_eq!(nodes_of(empty), [rate(2, 2)]);
    let text = DataType::Struct(vec![field("a", DataType::LargeUtf8)].into());
    assert_eq!(nodes_of(text), [rate(2, 2), topped(rate(7, 10), 34)]);
    let union = DataType::Union(
        UnionFields::try_new([0], [field("a", DataType::Int8)]).unwrap(),
        UnionMode::Sparse,
    );
    assert_eq!(nodes_of(union), [flat(20), topped(rate(5, 8), 56)]);
    let fixed_list = DataType::FixedSizeList(Arc::new(field("item", DataType::Int8)), 2);
    assert_eq!(nodes_of(fixed_list), [flat(8), topped(rate(5, 8), 56)]);
    let large_list = DataType::LargeList(Arc::new(field("item", DataType::Int8)));
    assert_eq!(
        nodes_of(large_list),
        [topped(rate(24, 24), 52), topped(rate(5, 8), 56)]
    );
}

#[test]
fn a_dictionary_nested_in_a_struct_gets_its_own_layout() {
    let inner = DataType::Dictionary(Box::new(DataType::Int32), Box::new(DataType::Utf8));
    let kind = DataType::Struct(vec![field("d", inner)].into());
    let schema = Arc::new(Schema::new(vec![Field::new("c", kind, true)]));
    let mut out = Vec::new();
    FileWriter::try_new(&mut out, &schema)
        .unwrap()
        .finish()
        .unwrap();
    let layouts = layout_of_footer(footer_bytes(&out));
    assert_eq!(
        layouts.into_values().map(|l| l.nodes).collect::<Vec<_>>(),
        [vec![topped(rate(3, 13), 26)]]
    );
}

#[test]
fn a_dictionary_inside_a_dictionary_is_one_key_node() {
    let values = DataType::List(Arc::new(field("item", DataType::Int8)));
    let inner = DataType::Dictionary(Box::new(DataType::Int32), Box::new(values));
    let list = DataType::List(Arc::new(field("item", inner)));
    let layouts = layout_of_footer(&dictionary_footer(list));
    let shapes: Vec<Vec<Node>> = layouts.into_values().map(|l| l.nodes).collect();
    assert_eq!(shapes.len(), 2);
    assert!(shapes.contains(&vec![topped(rate(18, 18), 22), topped(rate(3, 13), 60)]));
    assert!(shapes.contains(&vec![topped(rate(18, 18), 22), topped(rate(5, 8), 56)]));
}

fn dictionary_messages(columns: usize) -> Vec<Vec<u8>> {
    let all: ArrayRef = Arc::new(StringArray::from_iter_values(["a", "b", "c", "d"]));
    let out = dictionary_chain(&all, 2, columns, |_| 0, delta_options());
    let footer = root_as_footer(footer_bytes(&out)).unwrap();
    footer
        .dictionaries()
        .unwrap()
        .iter()
        .map(|block| {
            let at = block.offset() as usize;
            out[at..at + block.metaDataLength() as usize].to_vec()
        })
        .collect()
}

fn charged(message: &[u8], copies: &mut DeltaCopies, bytes: u64) -> Result<(), u64> {
    let skip = if message[..4] == [0xff; 4] { 8 } else { 4 };
    let message = root_as_message(&message[skip..]).unwrap();
    copies.charge_message(&message.header_as_dictionary_batch().unwrap(), bytes)
}

#[test]
fn a_dictionary_message_is_charged_as_a_delta_only_when_it_says_so() {
    let messages = dictionary_messages(1);
    assert_eq!(messages.len(), 2);
    let mut copies = copies(&[]);
    let size = DELTA_WORK_LIMIT * COPY_COST_DEN / (4 * COPY_COST_NUM) + BUFFER_PADDING * 3 + 1000;
    assert_eq!(charged(&messages[0], &mut copies, size), Ok(()));
    assert!(charged(&messages[1], &mut copies, 1).is_err());
}

#[test]
fn a_dictionary_message_is_charged_for_the_entries_of_every_delta_so_far() {
    let messages = dictionary_messages(1);
    let at = (DELTA_WORK_LIMIT - first_work(1)) / 16;
    let mut exact = copies(&[(0, one_node(flat(at)))]);
    assert_eq!(charged(&messages[0], &mut exact, 0), Ok(()));
    assert_eq!(charged(&messages[1], &mut exact, 0), Ok(()));
    let mut above = copies(&[(0, one_node(flat(at + 1)))]);
    assert_eq!(charged(&messages[0], &mut above, 0), Ok(()));
    assert!(charged(&messages[1], &mut above, 0).is_err());
}

#[test]
fn a_dictionary_message_is_charged_for_its_buffers() {
    let messages = dictionary_messages(1);
    let views = Layout {
        nodes: vec![flat(0)],
        views: true,
        backed: true,
    };
    let mut copies = copies(&[(0, views)]);
    assert_eq!(charged(&messages[0], &mut copies, 0), Ok(()));
    let mut deltas = 0;
    let mut work = 0;
    let refused_at = loop {
        deltas += 1;
        work += first_work(1) + (deltas + 1) * 3 * VIEW_BUFFER * 4;
        if work > DELTA_WORK_LIMIT {
            break deltas;
        }
    };
    for _ in 1..refused_at {
        assert_eq!(charged(&messages[1], &mut copies, 0), Ok(()));
    }
    assert!(charged(&messages[1], &mut copies, 0).is_err());
}

fn compressible_chain(messages: usize, codec: Option<CompressionType>) -> Vec<u8> {
    let options = delta_options().try_with_compression(codec).unwrap();
    let all: ArrayRef = Arc::new(StringArray::from_iter(
        (0..messages * 400).map(|i| (i != 1).then(|| format!("{i:0>200}"))),
    ));
    dictionary_chain(&all, 400, 1, |_| 0, options)
}

fn dictionary_bodies(file: &[u8]) -> Vec<(usize, Vec<(usize, usize)>)> {
    let footer = root_as_footer(footer_bytes(file)).unwrap();
    footer
        .dictionaries()
        .unwrap()
        .iter()
        .map(|block| {
            let at = block.offset() as usize;
            let meta = block.metaDataLength() as usize;
            let skip = if file[at..at + 4] == [0xff; 4] { 8 } else { 4 };
            let message = root_as_message(&file[at + skip..at + meta]).unwrap();
            let buffers = message
                .header_as_dictionary_batch()
                .and_then(|d| d.data())
                .and_then(|d| d.buffers())
                .unwrap()
                .iter()
                .map(|b| (b.offset() as usize, b.length() as usize))
                .collect();
            (at + meta, buffers)
        })
        .collect()
}

fn claim_decoded_size(file: &mut [u8], claim: u64) {
    for (body, buffers) in dictionary_bodies(file) {
        let (offset, _) = buffers
            .iter()
            .copied()
            .filter(|(at, length)| {
                *length >= 8 && file[body + at..body + at + 8] != (-1i64).to_le_bytes()
            })
            .max_by_key(|(_, length)| *length)
            .unwrap();
        file[body + offset..body + offset + 8].copy_from_slice(&claim.to_le_bytes());
    }
}

fn preflight_of(file: &[u8]) -> Result<Option<(u64, bool)>, crate::IqlebError> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("chain.arrow");
    std::fs::write(&path, file).unwrap();
    preflight(
        &path,
        &std::fs::File::open(&path).unwrap(),
        &crate::read::guard::Budget::new(&path, u64::MAX),
    )
}

#[test]
fn a_compressed_delta_chain_is_refused_exactly_when_its_declared_sizes_pass_the_bound() {
    let claim = super::errors::decode_limit() as u64 / 2;
    let refused_at = (2..)
        .find(|n: &u64| {
            claim as u128 * 4 * COPY_COST_NUM as u128 / COPY_COST_DEN as u128
                * (*n as u128 * (*n as u128 + 1) / 2)
                > DELTA_WORK_LIMIT as u128
        })
        .unwrap();
    let chain = |messages: u64| {
        let mut file = compressible_chain(messages as usize + 1, Some(CompressionType::LZ4_FRAME));
        claim_decoded_size(&mut file, claim);
        file
    };
    assert!(preflight_of(&chain(refused_at - 2)).is_ok());
    let refusal = preflight_of(&chain(refused_at)).unwrap_err();
    assert!(matches!(refusal, crate::IqlebError::NeedsMemory { .. }));
    assert!(format!("{refusal:?}").contains("Arrow IPC delta dictionary copying"));
}

#[test]
fn a_batch_is_charged_its_buffer_lengths_or_its_declared_decoded_sizes() {
    for codec in [None, Some(CompressionType::LZ4_FRAME)] {
        let file = compressible_chain(2, codec);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chain.arrow");
        std::fs::write(&path, &file).unwrap();
        let handle = std::fs::File::open(&path).unwrap();
        let mut compressed_buffers = Vec::new();
        for (body, buffers) in dictionary_bodies(&file) {
            compressed_buffers.push(
                buffers
                    .iter()
                    .filter(|&&(at, length)| {
                        codec.is_some()
                            && length >= 8
                            && file[body + at..body + at + 8] != (-1i64).to_le_bytes()
                    })
                    .count(),
            );
            let expected: u64 = buffers
                .iter()
                .map(|&(at, length)| {
                    let prefix = (codec.is_some() && length >= 8).then(|| {
                        i64::from_le_bytes(file[body + at..body + at + 8].try_into().unwrap())
                    });
                    match prefix {
                        Some(-1) => length as u64 - 8,
                        Some(size) => size as u64,
                        None => length as u64,
                    }
                })
                .sum();
            let footer = root_as_footer(footer_bytes(&file)).unwrap();
            let block = footer
                .dictionaries()
                .unwrap()
                .iter()
                .find(|block| (block.offset() + i64::from(block.metaDataLength())) as usize == body)
                .unwrap();
            let at = block.offset() as usize;
            let skip = if file[at..at + 4] == [0xff; 4] { 8 } else { 4 };
            let message = root_as_message(&file[at + skip..body]).unwrap();
            let data = message
                .header_as_dictionary_batch()
                .unwrap()
                .data()
                .unwrap();
            let charged = check_batch(
                &path,
                &handle,
                &data,
                body as u64,
                block.bodyLength() as u64,
                0,
                0,
            )
            .unwrap();
            assert_eq!(charged, expected);
        }
        assert!(codec.is_none() || compressed_buffers.iter().any(|count| *count >= 2));
    }
}

#[test]
fn charges_that_overflow_saturate_instead_of_wrapping() {
    let heavy = one_node(flat(10));
    let wrapped = (1u64 << 62) + 1;
    assert!(copies(&[(1, heavy.clone())])
        .charge(plain(1, true, 0, &[wrapped], 0))
        .is_err());
    let mut chain = copies(&[(1, heavy)]);
    assert_eq!(chain.charge(plain(1, false, 0, &[1 << 63], 0)), Ok(()));
    assert!(chain.charge(plain(1, true, 0, &[1 << 63], 0)).is_err());
    assert!(copies(&[])
        .charge(bytes_only(1, true, (1 << 62) + 1))
        .is_err());
    let views = Layout {
        nodes: vec![flat(0)],
        views: true,
        backed: true,
    };
    assert!(super::deltas::DeltaCopies::new([(1, views)].into())
        .charge(plain(1, true, 0, &[0], (1 << 62) + 1))
        .is_err());
    let mut refused = copies(&[(1, one_node(flat(10)))]);
    assert!(refused.charge(plain(1, true, 0, &[u64::MAX], 0)).is_err());
    assert!(refused.charge(plain(1, true, 0, &[1], 0)).is_err());
    assert!(refused.charge(plain(2, true, 0, &[], 0)).is_err());
}

#[test]
fn a_dictionary_message_is_charged_net_of_its_padding_and_its_entry_allowance() {
    let messages = dictionary_messages(1);
    let allowance = 3 * BUFFER_PADDING + 2 * ENTRY_ALLOWANCE;
    let budget = DELTA_WORK_LIMIT - first_work(0) - 4 * UNKNOWN_NODE * 4;
    let mut held = budget * COPY_COST_DEN / (4 * COPY_COST_NUM);
    while copy_work(held + 1, 4) <= budget {
        held += 1;
    }
    while copy_work(held, 4) > budget {
        held -= 1;
    }
    let mut at_limit = copies(&[]);
    assert_eq!(
        charged(&messages[0], &mut at_limit, held + allowance),
        Ok(())
    );
    assert_eq!(charged(&messages[1], &mut at_limit, allowance), Ok(()));
    let mut above = copies(&[]);
    assert_eq!(
        charged(&messages[0], &mut above, held + 1 + allowance),
        Ok(())
    );
    assert!(charged(&messages[1], &mut above, allowance).is_err());
}

#[test]
fn dictionary_ids_read_from_real_messages_are_charged_separately() {
    let messages = dictionary_messages(2);
    assert_eq!(messages.len(), 4);
    let budget = DELTA_WORK_LIMIT - 2 * first_work(2);
    let run = |weight: u64| {
        let layout = one_node(flat(weight));
        let mut chain = copies(&[(0, layout.clone()), (1, layout)]);
        messages.iter().try_for_each(|m| charged(m, &mut chain, 0))
    };
    assert_eq!(run(budget / 32), Ok(()));
    assert!(run(budget / 32 + 1).is_err());
}

#[test]
fn a_chain_of_decimals_is_weighed_by_the_schema_of_its_file() {
    let per_delta = 1000u64;
    let chain_work = |weight: u64, deltas: u64| -> u64 {
        (1..=deltas)
            .map(|i| first_work(1) + i * per_delta * weight * 4)
            .sum()
    };
    let unknown_refuses_at = (1..)
        .find(|n| chain_work(UNKNOWN_NODE, *n) > DELTA_WORK_LIMIT)
        .unwrap();
    assert!(chain_work(110, unknown_refuses_at) < DELTA_WORK_LIMIT);
    let chain = |deltas: u64| {
        let all = arrow::array::Decimal128Array::from_iter_values(0..(deltas * per_delta) as i128)
            .with_precision_and_scale(20, 0)
            .unwrap();
        let all: ArrayRef = Arc::new(all);
        dictionary_chain(&all, per_delta as usize, 1, |_| 0, delta_options())
    };
    assert!(preflight_of(&chain(unknown_refuses_at)).is_ok());
    assert!(preflight_of(&chain(3 * unknown_refuses_at)).is_err());
}

#[test]
fn the_fixed_cost_of_a_message_is_pinned_to_literal_work() {
    let mut none = copies(&[]);
    none.charge(bytes_only(1, true, 0)).unwrap();
    assert_eq!(none.work(), 20_000);
    let layout = || one_node(flat(0));
    let mut three = copies(&[(1, layout()), (2, layout()), (3, layout())]);
    three.charge(plain(1, true, 0, &[0], 0)).unwrap();
    assert_eq!(three.work(), 20_324);
}

#[test]
fn the_copy_cost_is_pinned_to_literal_work() {
    let mut small = copies(&[]);
    small.charge(bytes_only(1, true, 1000)).unwrap();
    assert_eq!(small.work(), 20_000 + 468);
    let mut large = copies(&[]);
    large.charge(bytes_only(1, true, 4 * 1024 * 1024)).unwrap();
    assert_eq!(large.work(), 20_000 + 4 * 1024 * 1024 * 4 * 15 / 32);
}

#[test]
fn view_buffers_and_unknown_nodes_are_pinned_to_literal_work() {
    let views = Layout {
        nodes: vec![flat(0)],
        views: true,
        backed: true,
    };
    let mut chain = copies(&[(1, views)]);
    chain.charge(plain(1, true, 1000, &[0], 10)).unwrap();
    assert_eq!(chain.work(), 20_108 + 2320);
    let mut unknown = copies(&[]);
    unknown.charge(plain(1, true, 0, &[10], 0)).unwrap();
    assert_eq!(unknown.work(), 20_000 + 12_000);
}

#[test]
fn a_real_message_is_charged_net_of_padding_and_allowance_in_literal_work() {
    let messages = dictionary_messages(1);
    let mut chain = copies(&[]);
    charged(&messages[0], &mut chain, 5000).unwrap();
    charged(&messages[1], &mut chain, 10_000).unwrap();
    assert_eq!(chain.work(), 20_000 + 6821 + 4800);
    let mut tiered = copies(&[]);
    charged(&messages[0], &mut tiered, 1024 * 1024 + 100).unwrap();
    charged(&messages[1], &mut tiered, 0).unwrap();
    assert_eq!(tiered.work(), 20_000 + 491_461 + 4800);
}

fn boolean_chain(deltas: u64, per_delta: u64) -> Option<u64> {
    let layout = layout_of(DataType::Boolean);
    let mut chain = copies(&[(1, layout)]);
    (1..=deltas).find(|_| chain.charge(plain(1, true, 0, &[per_delta], 0)).is_err())
}

#[test]
fn a_chain_of_booleans_is_charged_for_the_bitmaps_it_copies() {
    assert_eq!(boolean_chain(20_000, 8000), Some(4475));
    assert_eq!(boolean_chain(100_000, 1000), Some(12_786));
    assert_eq!(boolean_chain(4474, 8000), None);
}

#[test]
fn the_work_limit_and_the_reported_copy_size_are_pinned_to_literal_values() {
    let layout = one_node(flat(10));
    let charge =
        |entries: u64| copies(&[(1, layout.clone())]).charge(plain(1, true, 0, &[entries], 0));
    assert_eq!(charge(999_999_497), Ok(()));
    assert_eq!(charge(999_999_498), Err(30_064_771_093));
    assert_eq!(charge(2_000_000_000), Err(60_129_557_257));
}

#[test]
fn entries_from_the_cliff_cost_the_top_rate() {
    let layout = one_node(Node {
        top: 100,
        ..rate(8, 40)
    });
    let charge = |entries: u64| delta_work(&layout, entries);
    assert_eq!(charge(2_999_999), 20_108 + 2_999_999 * 40);
    assert_eq!(charge(3_000_000), 20_108 + 3_000_000 * 100);
    let early = one_node(Node {
        top: 100,
        cliff: 5000,
        step: 1000,
        ..rate(8, 40)
    });
    assert_eq!(delta_work(&early, 5000), 20_108 + 5000 * 100);
}

#[test]
fn a_node_with_a_divisor_costs_a_share_of_its_rate() {
    let layout = one_node(Node {
        den: 4,
        ..rate(10, 10)
    });
    assert_eq!(delta_work(&layout, 1000), 20_108 + 2500);
}

#[test]
fn a_chain_of_int8_values_is_refused_at_the_literal_delta_count_that_passes_the_limit() {
    let chain = |deltas: u64| {
        let per_delta = 2000u64;
        let all: ArrayRef = Arc::new(arrow::array::Int8Array::from_iter_values(
            (0..deltas * per_delta).map(|n| (n % 100) as i8),
        ));
        dictionary_chain(&all, per_delta as usize, 1, |_| 0, delta_options())
    };
    assert!(preflight_of(&chain(1624)).is_ok());
    assert!(preflight_of(&chain(1625)).is_err());
}

fn plausible(message: &[u8], copies: &DeltaCopies, bytes: u64) -> bool {
    let skip = if message[..4] == [0xff; 4] { 8 } else { 4 };
    let message = root_as_message(&message[skip..]).unwrap();
    copies.plausible(&message.header_as_dictionary_batch().unwrap(), bytes)
}

#[test]
fn a_dictionary_with_more_entries_than_its_body_can_hold_is_implausible() {
    let messages = dictionary_messages(1);
    let backed = copies(&[(0, layout_of(DataType::Utf8))]);
    assert!(!plausible(&messages[1], &backed, 0));
    assert!(plausible(&messages[1], &backed, 1));
    let bare = copies(&[(0, layout_of(DataType::Null))]);
    assert!(plausible(&messages[1], &bare, 0));
    assert!(plausible(&messages[1], &copies(&[]), 0));
    for values in [
        DataType::Struct(Vec::<Field>::new().into()),
        DataType::FixedSizeBinary(0),
        DataType::Struct(vec![field("a", DataType::Null)].into()),
    ] {
        assert!(!layout_of(values).backed);
    }
    assert!(layout_of(DataType::Boolean).backed);
    assert!(layout_of(DataType::Struct(vec![field("a", DataType::Int8)].into())).backed);
}

#[test]
fn a_delta_with_an_inflated_entry_count_is_a_damaged_column_not_a_memory_refusal() {
    let all: ArrayRef = Arc::new(Int32Array::from_iter_values(0..20_000));
    let mut file = dictionary_chain(&all, 5000, 1, |_| 0, delta_options());
    assert!(preflight_of(&file).is_ok());
    let mut window = 5000i64.to_le_bytes().to_vec();
    window.extend(0i64.to_le_bytes());
    let at = file
        .windows(16)
        .enumerate()
        .filter(|(_, bytes)| *bytes == window)
        .map(|(at, _)| at)
        .nth(1)
        .unwrap();
    file[at..at + 8].copy_from_slice(&4_000_000_000_000i64.to_le_bytes());
    let error = preflight_of(&file).unwrap_err().to_string();
    assert!(error.ends_with(DAMAGED_COLUMN), "{error}");
}

fn dictionary_message_of(entries: usize) -> Vec<u8> {
    let values: ArrayRef = Arc::new(StringArray::from_iter_values(
        (0..entries).map(|n| n.to_string()),
    ));
    let out = dictionary_chain(&values, entries, 1, |_| 0, IpcWriteOptions::default());
    let footer = root_as_footer(footer_bytes(&out)).unwrap();
    let block = footer.dictionaries().unwrap().get(0);
    let at = block.offset() as usize;
    out[at..at + block.metaDataLength() as usize].to_vec()
}

#[test]
fn a_dictionary_may_hold_eight_entries_for_every_byte_of_its_body() {
    let layouts = copies(&[(0, layout_of(DataType::Utf8))]);
    assert!(plausible(&dictionary_message_of(8), &layouts, 1));
    assert!(!plausible(&dictionary_message_of(9), &layouts, 1));
    assert!(!plausible(&dictionary_message_of(1), &layouts, 0));
    assert!(plausible(&dictionary_message_of(16), &layouts, 2));
    assert!(!plausible(&dictionary_message_of(17), &layouts, 2));
}

#[test]
fn the_children_of_a_one_field_struct_keep_the_top_rate_floor() {
    let one = DataType::Struct(vec![field("a", DataType::Date32)].into());
    let child = Node {
        top: 26,
        ..rate(5, 10)
    };
    assert_eq!(nodes_of(one), [rate(2, 2), child]);
}

#[test]
fn the_children_of_a_struct_cost_at_least_half_their_own_rates() {
    let one = DataType::Struct(vec![field("a", DataType::Date64)].into());
    let child = Node {
        top: 26,
        ..rate(14, 20)
    };
    assert_eq!(nodes_of(one), [rate(2, 2), child]);
}

#[test]
fn every_view_and_list_view_type_has_its_own_weight() {
    let item = Arc::new(field("item", DataType::Int8));
    assert_eq!(nodes_of(DataType::BinaryView), [topped(rate(76, 76), 152)]);
    assert_eq!(
        nodes_of(DataType::ListView(item.clone())),
        [flat(8), topped(rate(5, 8), 56)]
    );
    assert_eq!(
        nodes_of(DataType::LargeListView(item)),
        [flat(8), topped(rate(5, 8), 56)]
    );
}

#[test]
fn a_huge_body_leaves_room_for_every_entry_instead_of_wrapping_to_none() {
    let layouts = copies(&[(0, layout_of(DataType::Utf8))]);
    assert!(plausible(
        &dictionary_message_of(9),
        &layouts,
        (1 << 61) + 1
    ));
}

#[test]
fn held_bytes_saturate_so_the_cache_share_stays_at_its_maximum() {
    let charge = |bytes: u64| {
        let mut chain = copies(&[]);
        let mut first = bytes_only(1, true, bytes);
        first.copied = 1_000_000;
        chain.charge(first).unwrap();
        let mut second = bytes_only(1, true, bytes);
        second.copied = 0;
        chain.charge(second).unwrap();
        chain.work()
    };
    let fixed = 2 * first_work(0);
    assert_eq!(charge(1 << 63), fixed + copy_work(1_000_000, 4) * 2);
}
