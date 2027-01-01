use crate::common::ipc_file::ipc_file;
use crate::common::options::options_for;
use arrow::array::{
    Array, ArrayRef, Decimal128Array, ListArray, MapArray, RecordBatch, StringArray, StructArray,
    TimestampSecondArray,
};
use arrow::buffer::OffsetBuffer;
use arrow::datatypes::{DataType, Field, Fields, Schema, TimeUnit};
use iqleb_core::{convert, OutputFormat};
use std::sync::Arc;

const OFFSETS: &str = include_str!("fixtures/nested_timestamp_zone/offsets.txt");

#[derive(Clone, Copy, Debug)]
enum Shape {
    Struct,
    List,
    Map,
}

fn rows() -> Vec<(&'static str, i64, i32)> {
    OFFSETS
        .lines()
        .map(|line| {
            let mut fields = line.split(' ');
            let zone = fields.next().unwrap();
            let seconds = fields.next().unwrap().parse().unwrap();
            let offset = fields.next().unwrap().parse().unwrap();
            (zone, seconds, offset)
        })
        .collect()
}

fn rfc3339(seconds: i64, offset: i32) -> String {
    chrono::DateTime::from_timestamp(seconds, 0)
        .unwrap()
        .with_timezone(&chrono::FixedOffset::east_opt(offset).unwrap())
        .to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true)
}

fn instants(zone: &str) -> Vec<(i64, String)> {
    rows()
        .into_iter()
        .filter(|(z, _, _)| *z == zone)
        .map(|(_, t, o)| (t, rfc3339(t, o)))
        .collect()
}

fn zones() -> Vec<&'static str> {
    let mut zones: Vec<&str> = rows().into_iter().map(|(z, _, _)| z).collect();
    zones.dedup();
    zones
}

fn leaf(shape: Shape, zone: &str, seconds: Vec<i64>) -> ArrayRef {
    let rows = seconds.len();
    let type_ = DataType::Timestamp(TimeUnit::Second, Some(zone.into()));
    let times: ArrayRef = Arc::new(TimestampSecondArray::from(seconds).with_timezone(zone));
    match shape {
        Shape::Struct => Arc::new(StructArray::from(vec![(
            Arc::new(Field::new("t", type_, true)),
            times,
        )])),
        Shape::List => Arc::new(ListArray::new(
            Arc::new(Field::new("item", type_, true)),
            OffsetBuffer::from_lengths(vec![1; rows]),
            times,
            None,
        )),
        Shape::Map => {
            let keys: ArrayRef = Arc::new(StringArray::from(vec!["k"; rows]));
            let fields = Fields::from(vec![
                Field::new("keys", DataType::Utf8, false),
                Field::new("values", type_, true),
            ]);
            let entries = StructArray::new(fields, vec![keys, times], None);
            let entries_field = Arc::new(Field::new("entries", entries.data_type().clone(), false));
            Arc::new(
                MapArray::try_new(
                    entries_field,
                    OffsetBuffer::from_lengths(vec![1; rows]),
                    entries,
                    None,
                    false,
                )
                .unwrap(),
            )
        }
    }
}

fn column(shape: Shape, with_decimal: bool, zone: &str, seconds: Vec<i64>) -> ArrayRef {
    let rows = seconds.len();
    let inner = leaf(shape, zone, seconds);
    if !with_decimal {
        return inner;
    }
    let decimals: ArrayRef = Arc::new(
        Decimal128Array::from(vec![1_i128; rows])
            .with_precision_and_scale(3, 0)
            .unwrap(),
    );
    Arc::new(StructArray::from(vec![
        (
            Arc::new(Field::new("v", inner.data_type().clone(), true)),
            inner,
        ),
        (
            Arc::new(Field::new("d", decimals.data_type().clone(), true)),
            decimals,
        ),
    ]))
}

fn expected(shape: Shape, with_decimal: bool, text: &str) -> String {
    let inner = match shape {
        Shape::Struct => format!("{{\"t\":\"{text}\"}}"),
        Shape::List => format!("[\"{text}\"]"),
        Shape::Map => format!("{{\"k\":\"{text}\"}}"),
    };
    if with_decimal {
        format!("{{\"v\":{inner},\"d\":1}}")
    } else {
        inner
    }
}

fn cells(shape: Shape, with_decimal: bool, zone: &str, seconds: Vec<i64>) -> Vec<String> {
    write_and_read(column(shape, with_decimal, zone, seconds))
}

fn write_and_read(array: ArrayRef) -> Vec<String> {
    let schema = Arc::new(Schema::new(vec![Field::new(
        "c",
        array.data_type().clone(),
        true,
    )]));
    let batch = RecordBatch::try_new(schema, vec![array]).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.arrow");
    std::fs::write(&input, ipc_file(&batch)).unwrap();
    let output = dir.path().join("out.csv");
    let options = options_for(OutputFormat::Csv);
    convert(&input, &output, &options, |_| {}).unwrap();
    std::fs::read_to_string(&output)
        .unwrap()
        .lines()
        .skip(1)
        .map(|line| match line.strip_prefix('"') {
            Some(quoted) => quoted.strip_suffix('"').unwrap().replace("\"\"", "\""),
            None => line.to_string(),
        })
        .collect()
}

fn utc_wall_clock(seconds: i64) -> String {
    chrono::DateTime::from_timestamp(seconds, 0)
        .unwrap()
        .naive_utc()
        .format("%Y-%m-%dT%H:%M:%S")
        .to_string()
}

fn check_zone_offsets(shape: Shape) {
    for zone in zones() {
        let rows = instants(zone);
        let got = cells(shape, true, zone, rows.iter().map(|r| r.0).collect());
        let want: Vec<String> = rows.iter().map(|r| expected(shape, true, &r.1)).collect();
        assert_eq!(got, want, "{shape:?} {zone}");
    }
}

fn check_without_decimal(shape: Shape) {
    for zone in zones() {
        let rows = instants(zone);
        let got = cells(shape, false, zone, rows.iter().map(|r| r.0).collect());
        let want: Vec<String> = rows
            .iter()
            .map(|r| expected(shape, false, &utc_wall_clock(r.0)))
            .collect();
        assert_eq!(got, want, "{shape:?} {zone}");
    }
}

#[test]
fn a_struct_with_a_decimal_follows_the_last_yearly_rule_of_a_zone_from_2100_on() {
    check_zone_offsets(Shape::Struct);
}

#[test]
fn a_list_with_a_decimal_follows_the_last_yearly_rule_of_a_zone_from_2100_on() {
    check_zone_offsets(Shape::List);
}

#[test]
fn a_map_with_a_decimal_follows_the_last_yearly_rule_of_a_zone_from_2100_on() {
    check_zone_offsets(Shape::Map);
}

#[test]
fn a_struct_without_a_decimal_keeps_the_utc_wall_clock_in_every_year() {
    check_without_decimal(Shape::Struct);
}

#[test]
fn a_list_without_a_decimal_keeps_the_utc_wall_clock_in_every_year() {
    check_without_decimal(Shape::List);
}

#[test]
fn a_map_without_a_decimal_keeps_the_utc_wall_clock_in_every_year() {
    check_without_decimal(Shape::Map);
}

#[test]
fn zones_that_alternate_inside_one_struct_each_keep_their_own_rule_from_2100_on() {
    let zones = zones();
    let shared: Vec<(i64, usize)> = instants("Europe/Berlin")
        .into_iter()
        .map(|(t, _)| t)
        .filter(|t| zones.iter().all(|z| instants(z).iter().any(|r| r.0 == *t)))
        .enumerate()
        .map(|(row, t)| (t, row))
        .collect();
    let seconds: Vec<i64> = shared.iter().map(|r| r.0).collect();
    let mut fields: Vec<(Arc<Field>, ArrayRef)> = Vec::new();
    for (index, zone) in zones.iter().enumerate() {
        let times: ArrayRef =
            Arc::new(TimestampSecondArray::from(seconds.clone()).with_timezone(*zone));
        fields.push((
            Arc::new(Field::new(
                format!("f{index}"),
                times.data_type().clone(),
                true,
            )),
            times,
        ));
    }
    let decimals: ArrayRef = Arc::new(
        Decimal128Array::from(vec![1_i128; seconds.len()])
            .with_precision_and_scale(3, 0)
            .unwrap(),
    );
    fields.push((
        Arc::new(Field::new("d", decimals.data_type().clone(), true)),
        decimals,
    ));
    let array: ArrayRef = Arc::new(StructArray::from(fields));
    let got = write_and_read(array);
    let want: Vec<String> = seconds
        .iter()
        .map(|t| {
            let members: Vec<String> = zones
                .iter()
                .enumerate()
                .map(|(index, zone)| {
                    let text = instants(zone).into_iter().find(|r| r.0 == *t).unwrap().1;
                    format!("\"f{index}\":\"{text}\"")
                })
                .collect();
            format!("{{{},\"d\":1}}", members.join(","))
        })
        .collect();
    assert_eq!(got, want);
}
