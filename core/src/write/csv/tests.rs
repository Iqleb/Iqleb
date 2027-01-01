use super::*;
use crate::format::LineEnding;
use crate::read::BatchSource;
use arrow::array::{Int64Array, RecordBatch, StringArray};
use arrow::datatypes::{DataType, Field, Schema, TimeUnit};
use std::sync::Arc;

mod granted_jobs;
mod temporal_text;

fn two_columns() -> Schema {
    Schema::new(vec![
        Field::new("id", DataType::Int64, true),
        Field::new("name", DataType::Utf8, true),
    ])
}

fn source(schema: Schema, batches: Vec<RecordBatch>) -> BatchSource {
    BatchSource {
        schema: Arc::new(schema),
        total_rows: Some(batches.iter().map(|b| b.num_rows() as u64).sum()),
        bytes_read: None,
        batches: Box::new(batches.into_iter().map(Ok)),
        note: None,
        metadata_stats: None,
    }
}

fn people(ids: &[i64], names: &[&str]) -> BatchSource {
    let schema = two_columns();
    let batch = RecordBatch::try_new(
        Arc::new(schema.clone()),
        vec![
            Arc::new(Int64Array::from(ids.to_vec())),
            Arc::new(StringArray::from(names.to_vec())),
        ],
    )
    .expect("build a batch");
    source(schema, vec![batch])
}

fn write_text_opts(
    source: BatchSource,
    delimiter: u8,
    header: bool,
    line_ending: LineEnding,
) -> String {
    let mut out: Vec<u8> = Vec::new();
    let mut progress = ProgressThrottle::new(|_| {}, None, 0, None);
    write_to(
        source,
        &mut out,
        Path::new("test input"),
        Path::new("test output"),
        delimiter,
        false,
        header,
        line_ending,
        &mut progress,
    )
    .expect("write delimited text");
    String::from_utf8(out).expect("delimited text output is UTF-8")
}

fn write_text(source: BatchSource, delimiter: u8) -> String {
    write_text_opts(source, delimiter, true, LineEnding::Lf)
}

fn write_lines(source: BatchSource) -> Vec<String> {
    write_text(source, b',').lines().map(String::from).collect()
}

#[test]
fn a_source_with_no_batches_still_writes_its_header() {
    assert_eq!(write_lines(source(two_columns(), vec![])), ["id,name"]);
}

#[test]
fn a_source_with_no_batches_and_no_header_writes_nothing() {
    assert_eq!(
        write_text_opts(source(two_columns(), vec![]), b',', false, LineEnding::Lf),
        ""
    );
}

#[test]
fn a_source_with_rows_writes_one_header_and_nothing_extra() {
    assert_eq!(
        write_lines(people(&[1, 2], &["Amina", "Omar"])),
        ["id,name", "1,Amina", "2,Omar"]
    );
}

fn string_batch(names: &[&str], values: &[&str]) -> (Schema, RecordBatch) {
    let schema = Schema::new(
        names
            .iter()
            .map(|n| Field::new(*n, DataType::Utf8, true))
            .collect::<Vec<_>>(),
    );
    let columns: Vec<Arc<dyn arrow::array::Array>> = values
        .iter()
        .map(|v| Arc::new(StringArray::from(vec![*v])) as _)
        .collect();
    let batch = RecordBatch::try_new(Arc::new(schema.clone()), columns).unwrap();
    (schema, batch)
}

#[test]
fn a_leading_bom_is_quoted_whatever_the_first_field_length() {
    for long in ["", "x", "a-much-longer-first-field-name"] {
        let name = format!("\u{feff}{long}");
        let (schema, batch) = string_batch(&[&name, "b"], &["1", "2"]);
        assert_eq!(
            write_text(source(schema, vec![batch]), b','),
            format!("\"{name}\",b\n1,2\n")
        );
    }
}

#[test]
fn a_leading_bom_is_quoted_before_a_tab_or_crlf() {
    let (schema, batch) = string_batch(&["\u{feff}a", "b"], &["1", "2"]);
    assert_eq!(
        write_text(source(schema.clone(), vec![batch.clone()]), b'\t'),
        "\"\u{feff}a\"\tb\n1\t2\n"
    );
    assert_eq!(
        write_text_opts(source(schema, vec![batch]), b',', true, LineEnding::Crlf),
        "\"\u{feff}a\",b\r\n1,2\r\n"
    );
}

#[test]
fn a_later_bom_is_left_alone_and_a_header_only_bom_is_quoted() {
    let (schema, batch) = string_batch(&["a", "\u{feff}b"], &["1", "\u{feff}2"]);
    assert_eq!(
        write_text(source(schema, vec![batch]), b','),
        "a,\u{feff}b\n1,\u{feff}2\n"
    );
    let (schema, _) = string_batch(&["\u{feff}only"], &["1"]);
    assert_eq!(
        write_text(source(schema, vec![]), b','),
        "\"\u{feff}only\"\n"
    );
}

fn pair(names: [&str; 2], rows: [[Option<&str>; 2]; 2]) -> BatchSource {
    let schema = Schema::new(
        names
            .iter()
            .map(|n| Field::new(*n, DataType::Utf8, true))
            .collect::<Vec<_>>(),
    );
    let batch = RecordBatch::try_new(
        Arc::new(schema.clone()),
        vec![
            Arc::new(StringArray::from(vec![rows[0][0], rows[1][0]])),
            Arc::new(StringArray::from(vec![rows[0][1], rows[1][1]])),
        ],
    )
    .unwrap();
    source(schema, vec![batch])
}

#[test]
fn a_sep_cell_followed_by_an_empty_cell_stays_two_fields() {
    for (delimiter, ending, newline) in [
        (b',', LineEnding::Lf, "\n"),
        (b'\t', LineEnding::Lf, "\n"),
        (b'|', LineEnding::Crlf, "\r\n"),
        (b';', LineEnding::Crlf, "\r\n"),
    ] {
        let d = delimiter as char;
        let rows = [[Some("sep="), None], [Some("x"), Some("y")]];
        assert_eq!(
            write_text_opts(pair(["a", "b"], rows), delimiter, false, ending),
            format!("\"sep=\"{d}{newline}x{d}y{newline}")
        );
        let rows = [[Some("1"), Some("2")], [Some("x"), Some("y")]];
        assert_eq!(
            write_text_opts(pair(["sep=", ""], rows), delimiter, true, ending),
            format!("\"sep=\"{d}{newline}1{d}2{newline}x{d}y{newline}")
        );
    }
}

#[test]
fn a_single_cell_that_reads_as_a_directive_is_quoted_whole() {
    let (schema, batch) = string_batch(&["sep=,"], &["1"]);
    assert_eq!(
        write_text(source(schema, vec![batch]), b','),
        "\"sep=,\"\n1\n"
    );
    let (schema, batch) = string_batch(&["sep=;"], &["1"]);
    assert_eq!(
        write_text(source(schema, vec![batch]), b','),
        "\"sep=;\"\n1\n"
    );
}

#[test]
fn a_source_without_header_writes_only_data_rows() {
    assert_eq!(
        write_text_opts(
            people(&[1, 2], &["Amina", "Omar"]),
            b',',
            false,
            LineEnding::Lf
        ),
        "1,Amina\n2,Omar\n"
    );
}

#[test]
fn crlf_line_endings_are_written() {
    assert_eq!(
        write_text_opts(people(&[1], &["Amina"]), b',', true, LineEnding::Crlf),
        "id,name\r\n1,Amina\r\n"
    );
}

#[test]
fn an_empty_batch_from_the_source_is_not_doubled() {
    let schema = two_columns();
    let empty = RecordBatch::new_empty(Arc::new(schema.clone()));
    assert_eq!(write_lines(source(schema, vec![empty])), ["id,name"]);
}

#[test]
fn changing_only_the_delimiter_keeps_headers_quotes_and_nulls() {
    let schema = Schema::new(vec![
        Field::new("comma", DataType::Utf8, true),
        Field::new("tab", DataType::Utf8, true),
        Field::new("quote", DataType::Utf8, true),
        Field::new("missing", DataType::Utf8, true),
    ]);
    let batch = RecordBatch::try_new(
        Arc::new(schema.clone()),
        vec![
            Arc::new(StringArray::from(vec![Some("a,b")])),
            Arc::new(StringArray::from(vec![Some("a\tb")])),
            Arc::new(StringArray::from(vec![Some("a\"b")])),
            Arc::new(StringArray::from(vec![None::<&str>])),
        ],
    )
    .expect("build a batch");

    assert_eq!(
        write_text(source(schema.clone(), vec![batch.clone()]), b','),
        "comma,tab,quote,missing\n\"a,b\",a\tb,\"a\"\"b\",\n"
    );
    assert_eq!(
        write_text(source(schema, vec![batch]), b'\t'),
        "comma\ttab\tquote\tmissing\na,b\t\"a\tb\"\t\"a\"\"b\"\t\n"
    );
}

#[test]
fn an_out_of_range_timestamp_is_refused_with_its_column_and_nothing_extra_is_written() {
    use arrow::array::TimestampMicrosecondArray;
    let schema = Schema::new(vec![Field::new(
        "valid_to",
        DataType::Timestamp(TimeUnit::Microsecond, None),
        true,
    )]);
    let batch = RecordBatch::try_new(
        Arc::new(schema.clone()),
        vec![Arc::new(TimestampMicrosecondArray::from(vec![
            Some(0),
            Some(i64::MAX),
        ]))],
    )
    .expect("build a batch");
    let mut out: Vec<u8> = Vec::new();
    let mut progress = ProgressThrottle::new(|_| {}, None, 0, None);
    let error = write_to(
        source(schema, vec![batch]),
        &mut out,
        Path::new("test input"),
        Path::new("test output"),
        b',',
        false,
        true,
        LineEnding::Lf,
        &mut progress,
    )
    .expect_err("out-of-range timestamp must be refused");
    assert_eq!(error.kind(), "temporal-out-of-range");
    assert!(error.to_string().contains("valid_to"), "{error}");
    assert!(out.is_empty());
}

fn delimited_writer_family(size: usize, seed: u64) -> RecordBatch {
    let mut state = seed;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let long: String = "\u{FDD0}".repeat(size);
    let cells = std::iter::once(long)
        .chain((0..size).map(|_| format!(" {}", next() % 1000)))
        .collect::<Vec<_>>();
    RecordBatch::try_from_iter([(
        "name",
        Arc::new(StringArray::from(cells)) as arrow::array::ArrayRef,
    )])
    .expect("build a batch")
}

fn setup_cost(size: usize) -> (usize, usize) {
    let batch = delimited_writer_family(size, 0x9E37_79B9_7F4A_7C15);
    marked::STEPS.with(|steps| steps.set(0));
    let marked = marked::MarkedBatch::new(&batch, b";").expect("the family needs marking");
    (
        marked::STEPS.with(|steps| steps.get()),
        marked.batch.get_array_memory_size(),
    )
}

#[test]
fn per_batch_setup_grows_linearly_from_n_to_8n() {
    let (small_steps, small_bytes) = setup_cost(128);
    let (large_steps, large_bytes) = setup_cost(1024);
    assert!(small_steps > 0);
    assert!(
        large_steps <= 16 * small_steps,
        "steps grew from {small_steps} to {large_steps}"
    );
    assert!(
        large_bytes <= 16 * small_bytes,
        "bytes grew from {small_bytes} to {large_bytes}"
    );
}

#[test]
fn a_marked_batch_restores_every_cell_next_to_noncharacters() {
    let values = [
        " 7",
        "\u{FDD0}",
        "\u{FDD0}\u{FDE0}\u{FDD0}",
        "\u{FDD0}\u{FDE1}\u{FDD0}\u{FDE0}\u{FDD0}",
        "\u{FDD0}\u{FDD1}\u{FDD0}",
        "plain",
    ];
    let batch = RecordBatch::try_from_iter([(
        "\u{FDD0}\u{FDE2}\u{FDD0}",
        Arc::new(StringArray::from(values.to_vec())) as arrow::array::ArrayRef,
    )])
    .expect("build a batch");
    let schema = batch.schema().as_ref().clone();
    let expected = format!(
        "{}\n\" 7\"\n{}\n",
        schema.field(0).name(),
        values[1..].join("\n")
    );
    assert_eq!(
        write_text_opts(source(schema, vec![batch]), b';', true, LineEnding::Lf),
        expected
    );
}
