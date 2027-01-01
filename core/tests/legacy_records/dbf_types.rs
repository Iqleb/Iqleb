use super::support::*;
use iqleb_core::{convert, ConvertOptions, OutputFormat};

#[test]
fn every_field_type_maps_as_documented() {
    let dir = tempfile::tempdir().unwrap();
    let fields = [
        field("NAME", b'C', 8, 0),
        field("COUNT", b'N', 5, 0),
        field("PRICE", b'N', 8, 2),
        field("RATIO", b'F', 8, 3),
        field("ACTIVE", b'L', 1, 0),
        field("BORN", b'D', 8, 0),
    ];
    let rows = [
        record(
            0x20,
            &[
                pad(b"Ada", 8),
                right("42", 5),
                right("1234.50", 8),
                right("0.125", 8),
                b"T".to_vec(),
                b"19841231".to_vec(),
            ],
        ),
        record(
            0x20,
            &[
                pad(b"", 8),
                right("", 5),
                right("", 8),
                right("", 8),
                b"?".to_vec(),
                b"        ".to_vec(),
            ],
        ),
        record(
            0x20,
            &[
                pad(b"Bo", 8),
                right("-7", 5),
                right("-0.05", 8),
                right("2", 8),
                b"n".to_vec(),
                b"20000229".to_vec(),
            ],
        ),
    ];
    let path = write(dir.path(), "types.dbf", &table(0x03, 0x03, &fields, &rows));
    assert_eq!(
        dbf_csv(&path),
        "NAME,COUNT,PRICE,RATIO,ACTIVE,BORN\nAda,42,1234.50,0.125,true,1984-12-31\n,,,,,\nBo,-7,-0.05,2.0,false,2000-02-29\n"
    );
    let parquet = path.with_extension("parquet");
    let options = ConvertOptions {
        to: OutputFormat::Parquet,
        ..Default::default()
    };
    convert(&path, &parquet, &options, |_| {}).unwrap();
    let info = iqleb_core::inspect(&parquet, None).unwrap();
    let types: Vec<_> = info
        .columns
        .iter()
        .map(|c| (c.name.as_str(), c.ui_type.to_string()))
        .collect();
    assert_eq!(
        types,
        [
            ("NAME", "string".to_owned()),
            ("COUNT", "integer".to_owned()),
            ("PRICE", "string".to_owned()),
            ("RATIO", "float".to_owned()),
            ("ACTIVE", "boolean".to_owned()),
            ("BORN", "date".to_owned()),
        ]
    );
}

#[test]
fn deleted_records_are_skipped_and_counted() {
    let dir = tempfile::tempdir().unwrap();
    let fields = [field("ID", b'N', 3, 0)];
    let rows = [
        record(0x20, &[right("1", 3)]),
        record(0x2A, &[right("2", 3)]),
        record(0x20, &[right("3", 3)]),
        record(0x2A, &[right("4", 3)]),
    ];
    let path = write(dir.path(), "gone.dbf", &table(0x03, 0x03, &fields, &rows));
    let info = iqleb_core::inspect(&path, None).unwrap();
    assert_eq!(info.row_count, Some(2));
    assert!(
        info.notes
            .iter()
            .any(|n| n.contains("2 records flagged as deleted")),
        "{:?}",
        info.notes
    );
    assert_eq!(dbf_csv(&path), "ID\n1\n3\n");
}

#[test]
fn foxpro_types_and_null_flags_map_as_documented() {
    let dir = tempfile::tempdir().unwrap();
    let mut nullable = field("OPT", b'I', 4, 0);
    nullable.flags = 0x02;
    let mut hidden = field("_NullFlags", b'0', 1, 0);
    hidden.flags = 0x05;
    let fields = [
        field("N32", b'I', 4, 0),
        field("DBL", b'B', 8, 0),
        field("CASH", b'Y', 8, 0),
        field("AT", b'T', 8, 0),
        nullable,
        hidden,
    ];
    let julian_2000_01_01 = 2_451_545i32;
    let mut stamp = julian_2000_01_01.to_le_bytes().to_vec();
    stamp.extend_from_slice(&3_723_000i32.to_le_bytes());
    let row = |opt: i32, null_bit: u8| {
        record(
            0x20,
            &[
                (-5i32).to_le_bytes().to_vec(),
                1.5f64.to_le_bytes().to_vec(),
                (-12_5000i64).to_le_bytes().to_vec(),
                stamp.clone(),
                opt.to_le_bytes().to_vec(),
                vec![null_bit],
            ],
        )
    };
    let path = write(
        dir.path(),
        "fox.dbf",
        &table(0x30, 0x03, &fields, &[row(9, 0), row(0, 1)]),
    );
    assert_eq!(
        dbf_csv(&path),
        "N32,DBL,CASH,AT,OPT\n-5,1.5,-12.5000,2000-01-01T01:02:03,9\n-5,1.5,-12.5000,2000-01-01T01:02:03,\n"
    );
}

#[test]
fn a_table_without_deleted_records_carries_no_deleted_note() {
    let dir = tempfile::tempdir().unwrap();
    let fields = [field("ID", b'N', 3, 0)];
    let rows = [record(0x20, &[right("1", 3)])];
    let path = write(dir.path(), "kept.dbf", &table(0x03, 0x03, &fields, &rows));
    let info = iqleb_core::inspect(&path, None).unwrap();
    assert!(
        info.notes.iter().all(|n| !n.contains("deleted")),
        "{:?}",
        info.notes
    );
}

#[test]
fn one_deleted_record_is_counted_in_the_singular() {
    let dir = tempfile::tempdir().unwrap();
    let fields = [field("ID", b'N', 3, 0)];
    let rows = [
        record(0x20, &[right("1", 3)]),
        record(0x2A, &[right("2", 3)]),
    ];
    let path = write(dir.path(), "one.dbf", &table(0x03, 0x03, &fields, &rows));
    let info = iqleb_core::inspect(&path, None).unwrap();
    assert!(
        info.notes
            .iter()
            .any(|n| n.contains("Skipped 1 record flagged as deleted.")),
        "{:?}",
        info.notes
    );
}

#[test]
fn a_foxpro_time_outside_the_day_refuses() {
    let fields = [field("AT", b'T', 8, 0)];
    for millis in [-1i32, 86_400_000] {
        let mut stamp = 2_451_545i32.to_le_bytes().to_vec();
        stamp.extend_from_slice(&millis.to_le_bytes());
        let dir = tempfile::tempdir().unwrap();
        let path = write(
            dir.path(),
            "time.dbf",
            &table(0x30, 0x03, &fields, &[record(0x20, &[stamp])]),
        );
        let message = refusal(&path, &Default::default());
        assert!(
            message.contains(&format!("{millis} milliseconds is not a time of day")),
            "{message}"
        );
    }
}

#[test]
fn the_last_millisecond_of_a_day_reads() {
    let dir = tempfile::tempdir().unwrap();
    let fields = [field("AT", b'T', 8, 0)];
    let mut stamp = 2_451_545i32.to_le_bytes().to_vec();
    stamp.extend_from_slice(&86_399_999i32.to_le_bytes());
    let path = write(
        dir.path(),
        "last.dbf",
        &table(0x30, 0x03, &fields, &[record(0x20, &[stamp])]),
    );
    assert_eq!(dbf_csv(&path), "AT\n2000-01-01T23:59:59.999\n");
}

#[test]
fn progress_reports_the_record_bytes_read() {
    let dir = tempfile::tempdir().unwrap();
    let fields = [field("ID", b'N', 3, 0)];
    let rows = [
        record(0x20, &[right("1", 3)]),
        record(0x20, &[right("2", 3)]),
        record(0x20, &[right("3", 3)]),
    ];
    let path = write(dir.path(), "rows.dbf", &table(0x03, 0x03, &fields, &rows));
    let mut last = None;
    let options = iqleb_core::ConvertOptions {
        to: iqleb_core::OutputFormat::Csv,
        ..Default::default()
    };
    iqleb_core::convert(&path, &path.with_extension("out.csv"), &options, |p| {
        last = Some(p)
    })
    .unwrap();
    let last = last.expect("a progress report");
    assert_eq!(last.rows, 3);
    assert_eq!(last.bytes_read, Some(12));
}

#[test]
fn an_autoincrement_field_reads_as_a_32_bit_integer() {
    let dir = tempfile::tempdir().unwrap();
    let fields = [field("SEQ", b'+', 4, 0)];
    let rows = [
        record(0x20, &[7i32.to_le_bytes().to_vec()]),
        record(0x20, &[(-3i32).to_le_bytes().to_vec()]),
    ];
    let path = write(dir.path(), "t.dbf", &table(0x03, 0x03, &fields, &rows));
    assert_eq!(dbf_csv(&path), "SEQ\n7\n-3\n");
}

#[test]
fn a_float_field_reads_signs_and_exponents() {
    let dir = tempfile::tempdir().unwrap();
    let fields = [field("X", b'F', 10, 3)];
    let rows = [
        record(0x20, &[right("-2.5", 10)]),
        record(0x20, &[right("1.5E+2", 10)]),
        record(0x20, &[right("2.5e-1", 10)]),
    ];
    let path = write(dir.path(), "t.dbf", &table(0x03, 0x03, &fields, &rows));
    assert_eq!(dbf_csv(&path), "X\n-2.5\n150.0\n0.25\n");
}
