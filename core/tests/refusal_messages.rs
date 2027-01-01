use crate::common;

use arrow::array::{Int64Array, RecordBatch};
use arrow::datatypes::{DataType, Field, Schema};
use arrow::ipc::writer::StreamWriter;
use common::write_file;
use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat, SheetSelector};
use rusqlite::Connection;
use std::fs::File;
use std::path::Path;
use std::sync::Arc;

fn refusal(input: &Path, sheet: Option<SheetSelector>) -> IqlebError {
    let output = input.with_extension("out.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        sheet,
        ..Default::default()
    };
    convert(input, &output, &options, |_| {}).unwrap_err()
}

fn long(value: i64) -> Vec<u8> {
    let mut n = ((value << 1) ^ (value >> 63)) as u64;
    let mut out = Vec::new();
    while n & !0x7f != 0 {
        out.push((n & 0x7f) as u8 | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
    out
}

fn text(value: &[u8]) -> Vec<u8> {
    [long(value.len() as i64), value.to_vec()].concat()
}

fn avro_with(schema: &str, codec: &[u8]) -> Vec<u8> {
    let sync = [0u8; 16];
    let mut file = b"Obj\x01".to_vec();
    file.extend(long(2));
    for (key, value) in [
        (&b"avro.schema"[..], schema.as_bytes()),
        (b"avro.codec", codec),
    ] {
        file.extend(text(key));
        file.extend(text(value));
    }
    file.extend(long(0));
    file.extend(sync);
    let block = [long(1), long(2)].concat();
    file.extend(long(2));
    file.extend(long(block.len() as i64));
    file.extend(block);
    file.extend(sync);
    file
}

#[test]
fn an_arrow_ipc_stream_is_named_as_a_stream_not_called_invalid() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("stream.arrow");
    let schema = Arc::new(Schema::new(vec![Field::new("id", DataType::Int64, false)]));
    let batch =
        RecordBatch::try_new(schema.clone(), vec![Arc::new(Int64Array::from(vec![1, 2]))]).unwrap();
    let mut writer = StreamWriter::try_new(File::create(&path).unwrap(), &schema).unwrap();
    writer.write(&batch).unwrap();
    writer.finish().unwrap();

    let error = refusal(&path, None);
    assert_eq!(
        error.to_string(),
        format!(
            "Failed while reading '{}': it is an Arrow IPC stream, and Iqleb reads the Arrow IPC \
             file format (Feather V2) — save it as a file instead.",
            path.display()
        )
    );
    assert_eq!(error.kind(), "read-failed");
}

#[test]
fn a_feather_v1_file_is_named_as_such_not_called_invalid() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(
        dir.path(),
        "v1.feather",
        b"FEA1\x00\x00\x00\x00\x00\x00\x00\x00FEA1",
    );

    assert_eq!(
        refusal(&path, None).to_string(),
        format!(
            "Failed while reading '{}': it is a Feather V1 file, and Iqleb reads Feather V2 \
             (the Arrow IPC file format) — save it again with version 2.",
            path.display()
        )
    );
}

#[test]
fn a_corrupt_arrow_file_is_still_called_invalid() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(
        dir.path(),
        "junk.arrow",
        b"not an arrow file at all, just text",
    );

    assert_eq!(refusal(&path, None).kind(), "invalid-data");
}

#[test]
fn an_avro_codec_iqleb_does_not_read_is_named_with_the_ones_it_does() {
    let dir = tempfile::tempdir().unwrap();
    let record = r#"{"type":"record","name":"Row","fields":[{"name":"id","type":"long"}]}"#;
    for codec in ["bzip2", "xz"] {
        let path = write_file(
            dir.path(),
            &format!("{codec}.avro"),
            avro_with(record, codec.as_bytes()),
        );
        let error = refusal(&path, None);
        assert_eq!(
            error.to_string(),
            format!(
                "Failed while reading '{}': the Avro codec '{codec}' isn't supported — Iqleb \
                 reads null, deflate, snappy and zstandard.",
                path.display()
            )
        );
        assert_eq!(error.kind(), "read-failed");
    }
}

#[test]
fn avro_rows_that_are_not_records_are_not_called_invalid() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(dir.path(), "longs.avro", avro_with("\"long\"", b"null"));

    assert_eq!(
        refusal(&path, None).to_string(),
        format!(
            "Failed while reading '{}': its rows are long values, and Iqleb reads Avro files \
             whose rows are records.",
            path.display()
        )
    );
}

fn selectors(names: &[&str]) -> Vec<Option<SheetSelector>> {
    let mut selectors = vec![
        None,
        Some(SheetSelector::All),
        Some(SheetSelector::Index(0)),
        Some(SheetSelector::Index(3)),
        Some(SheetSelector::Numeric {
            text: "07".into(),
            index: 7,
        }),
    ];
    selectors.extend(
        names
            .iter()
            .map(|name| Some(SheetSelector::Name((*name).into()))),
    );
    selectors
}

fn only_unavailable_tables(dir: &Path, modules: &[(&str, &str)]) -> std::path::PathBuf {
    let path = dir.join("unavailable.db");
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch("CREATE TABLE seed (x)").unwrap();
    for (table, module) in modules {
        conn.execute_batch(&format!(
            "PRAGMA writable_schema = ON; \
             INSERT INTO sqlite_master (type, name, tbl_name, rootpage, sql) \
             VALUES ('table', '{table}', '{table}', 0, \
                     'CREATE VIRTUAL TABLE {table} USING {module}(a)'); \
             PRAGMA writable_schema = OFF"
        ))
        .unwrap();
    }
    conn.execute_batch(
        "PRAGMA writable_schema = ON; DELETE FROM sqlite_master WHERE name = 'seed'",
    )
    .unwrap();
    conn.close().unwrap();
    path
}

#[test]
fn every_selector_gets_the_no_tables_refusal_from_a_database_without_tables() {
    let dir = tempfile::tempdir().unwrap();
    for (name, sql) in [
        ("dropped.db", "CREATE TABLE t (x); DROP TABLE t"),
        ("views.db", "CREATE VIEW totals AS SELECT 1 AS n"),
    ] {
        let path = dir.path().join(name);
        Connection::open(&path).unwrap().execute_batch(sql).unwrap();
        for selector in selectors(&["t", "T"]) {
            let error = refusal(&path, selector);
            assert_eq!(error.kind(), "empty-input");
            assert_eq!(
                error.to_string(),
                format!(
                    "'{}' contains no data to convert — the database has no tables, and views \
                     aren't converted.",
                    path.display()
                )
            );
        }
    }
}

#[test]
fn every_selector_names_the_unavailable_table_of_a_database_without_readable_tables() {
    let dir = tempfile::tempdir().unwrap();
    let path = only_unavailable_tables(dir.path(), &[("ghost", "nosuchmod")]);

    for selector in selectors(&["other"]) {
        let error = refusal(&path, selector);
        assert_eq!(error.kind(), "empty-input");
        assert_eq!(
            error.to_string(),
            format!(
                "'{}' contains no data to convert — the database has no tables Iqleb can read, \
                 and views aren't converted ('ghost' needs the SQLite module 'nosuchmod', which \
                 this build of Iqleb doesn't include).",
                path.display()
            )
        );
    }
}

#[test]
fn naming_the_unavailable_table_keeps_the_module_refusal() {
    let dir = tempfile::tempdir().unwrap();
    let path = only_unavailable_tables(dir.path(), &[("ghost", "nosuchmod")]);

    assert_eq!(
        refusal(&path, Some(SheetSelector::Name("GHOST".into()))).to_string(),
        format!(
            "Failed while reading '{}': table 'ghost' needs the SQLite module 'nosuchmod', \
             which this build of Iqleb doesn't include",
            path.display()
        )
    );
}

#[test]
fn many_unavailable_tables_are_listed_up_to_a_bound() {
    let dir = tempfile::tempdir().unwrap();
    let path = only_unavailable_tables(
        dir.path(),
        &[
            ("a", "m1"),
            ("b", "m2"),
            ("c", "m3"),
            ("d", "m4"),
            ("e", "m5"),
        ],
    );

    let message = refusal(&path, None).to_string();
    assert!(
        message.contains(
            "('a' needs the SQLite module 'm1', which this build of Iqleb doesn't include; \
             'b' needs the SQLite module 'm2', which this build of Iqleb doesn't include; \
             'c' needs the SQLite module 'm3', which this build of Iqleb doesn't include; \
             and 2 more)"
        ),
        "{message}"
    );
}

#[test]
fn exactly_three_unavailable_tables_are_listed_without_a_remainder() {
    let dir = tempfile::tempdir().unwrap();
    let path = only_unavailable_tables(dir.path(), &[("a", "m1"), ("b", "m2"), ("c", "m3")]);

    let message = refusal(&path, None).to_string();
    assert!(
        message.contains("'c' needs the SQLite module 'm3'"),
        "{message}"
    );
    assert!(!message.contains("more"), "{message}");
}

#[test]
fn naming_a_view_says_it_is_a_view() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("views.db");
    Connection::open(&path)
        .unwrap()
        .execute_batch("CREATE TABLE t (x); CREATE VIEW totals AS SELECT 1 AS n")
        .unwrap();

    assert_eq!(
        refusal(&path, Some(SheetSelector::Name("totals".into()))).to_string(),
        format!(
            "Failed while reading '{}': 'totals' is a view, and Iqleb converts tables, not views.",
            path.display()
        )
    );
}

#[test]
fn naming_a_missing_table_still_lists_the_tables() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("one.db");
    Connection::open(&path)
        .unwrap()
        .execute_batch("CREATE TABLE t (x)")
        .unwrap();

    assert_eq!(
        refusal(&path, Some(SheetSelector::Name("nope".into()))).to_string(),
        "Table 'nope' not found. This database contains: t."
    );
}
