use super::support::file;
use std::sync::Arc;

use iqleb_core::{sheets, CsvOptions, FixedWidths, InputFormat};

use crate::support::{assert_both_refuse, assert_table_parity, inspected};

fn check(name: &str, bytes: &[u8], format: InputFormat, columns: usize, rows: u64) {
    let (_dir, input) = file(name, bytes);
    let (info, table) = assert_table_parity(&input, &CsvOptions::default(), None);
    assert_eq!(info.format, format);
    assert_eq!(info.columns.len(), columns);
    assert_eq!(info.row_count, Some(rows));
    assert_eq!(table.objects.len() as u64, rows);
}

#[test]
fn csv_with_quoted_line_breaks_and_blank_cells() {
    check(
        "a.csv",
        b"id,note,score\n1,\"two\nlines\",1.5\n2,,\n3,\"a,b\",2\n",
        InputFormat::Csv,
        3,
        3,
    );
}

#[test]
fn csv_with_a_header_and_no_rows() {
    check("a.csv", b"id,name\n", InputFormat::Csv, 2, 0);
}

#[test]
fn csv_with_repeated_headers_is_refused_by_both() {
    let (_dir, input) = file("a.csv", b"a,a\n1,2\n");
    let (inspected, converted) = assert_both_refuse(&input, &CsvOptions::default());
    assert_eq!(inspected, converted);
}

#[test]
fn csv_without_a_header_row() {
    let (_dir, input) = file("a.csv", b"1,x\n2,y\n");
    let options = CsvOptions {
        has_header: false,
        ..Default::default()
    };
    let (info, _) = assert_table_parity(&input, &options, None);
    assert_eq!(info.columns.len(), 2);
    assert_eq!(info.row_count, Some(2));
}

#[test]
fn tsv_keeps_commas_inside_cells() {
    check("a.tsv", b"k\tv\nx\t1,2\ny\t3\n", InputFormat::Tsv, 2, 2);
}

#[test]
fn psv_columns_and_rows() {
    check("a.psv", b"a|b|c\n1|2|3\n", InputFormat::Psv, 3, 1);
}

#[test]
fn delimited_txt_columns_and_rows() {
    check("a.txt", b"a\tb\n1\t2\n3\t4\n", InputFormat::Txt, 2, 2);
}

#[test]
fn a_long_csv_never_reports_a_different_row_count() {
    let mut text = String::from("n,label\n");
    for n in 0..200_000 {
        text.push_str(&format!("{n},r{n}\n"));
    }
    let (_dir, input) = file("a.csv", text.as_bytes());
    let (info, table) = assert_table_parity(&input, &CsvOptions::default(), None);
    assert_eq!(table.objects.len(), 200_000);
    assert!(!info.stats_scope.complete || info.row_count == Some(200_000));
}

#[test]
fn json_array_with_uneven_keys_and_nesting() {
    check(
        "a.json",
        br#"[{"a":1,"b":{"c":2}},{"a":2,"d":[1,2]},{"a":null}]"#,
        InputFormat::Json,
        3,
        3,
    );
}

#[test]
fn jsonl_skips_blank_lines_and_unions_keys() {
    check(
        "a.jsonl",
        b"{\"a\":1}\n\n{\"b\":\"x\"}\n{\"a\":3,\"b\":null}\n",
        InputFormat::Jsonl,
        2,
        3,
    );
}

fn record_types() -> &'static [u8] {
    b"<shop><item id=\"1\"><name>a</name></item><item id=\"2\"><name>b</name><price>3</price></item><owner><who>z</who></owner><owner><who>y</who></owner><owner><who>x</who></owner></shop>"
}

#[test]
fn xml_mixed_record_types_need_a_name_for_both() {
    let (_dir, input) = file("a.xml", record_types());
    let (inspected, converted) = assert_both_refuse(&input, &CsvOptions::default());
    assert_eq!(inspected, converted);
}

#[test]
fn xml_records_report_every_record_type_that_converts() {
    let (_dir, input) = file("a.xml", record_types());
    let tables: Vec<String> = sheets(&input)
        .expect("sheets")
        .into_iter()
        .map(|sheet| sheet.name)
        .collect();
    let mut rows = Vec::new();
    for name in ["item", "owner"] {
        let (info, table) = assert_table_parity(&input, &CsvOptions::default(), Some(name));
        assert_eq!(info.format, InputFormat::Xml);
        assert_eq!(info.inspected_sheet.as_deref(), Some(name));
        assert_eq!(info.sheet_names, tables);
        rows.push(table.objects.len());
    }
    assert_eq!(rows, [2, 3]);
}

#[test]
fn html_tables_report_every_table_that_converts() {
    let (_dir, input) = file(
        "a.html-tables",
        b"<html><body><table><tr><th>a</th><th>b</th></tr><tr><td>1</td><td>2</td></tr></table><p>x</p><table><caption>Second</caption><tr><th>c</th></tr><tr><td>3</td></tr><tr><td>4</td></tr><tr><td>5</td></tr></table></body></html>",
    );
    let first = inspected(&input, &CsvOptions::default(), None);
    assert_eq!(first.format, InputFormat::HtmlTables);
    assert_eq!(first.sheet_names.len(), 2);
    let mut shapes = Vec::new();
    for name in &first.sheet_names {
        let (info, table) = assert_table_parity(&input, &CsvOptions::default(), Some(name));
        assert_eq!(info.inspected_sheet.as_deref(), Some(name.as_str()));
        shapes.push((table.header.len(), table.objects.len()));
    }
    assert_eq!(shapes, [(2, 1), (1, 3)]);
}

fn dbf() -> Vec<u8> {
    let records: [&[u8]; 3] = [b" ab  12", b"*cd  34", b" ef  56"];
    let mut bytes = vec![0u8; 32];
    bytes[0] = 0x03;
    bytes[1..4].copy_from_slice(&[26, 1, 1]);
    bytes[4..8].copy_from_slice(&(records.len() as u32).to_le_bytes());
    bytes[8..10].copy_from_slice(&97u16.to_le_bytes());
    bytes[10..12].copy_from_slice(&7u16.to_le_bytes());
    bytes[29] = 0x03;
    for (name, kind, width) in [(b"NAME", b'C', 3u8), (b"NUMB", b'N', 3)] {
        let mut column = [0u8; 32];
        column[..4].copy_from_slice(name);
        column[11] = kind;
        column[16] = width;
        bytes.extend_from_slice(&column);
    }
    bytes.push(0x0D);
    for record in records {
        bytes.extend_from_slice(record);
    }
    bytes.push(0x1A);
    bytes
}

#[test]
fn dbf_row_count_leaves_out_deleted_records() {
    let (_dir, input) = file("a.dbf", &dbf());
    let (info, table) = assert_table_parity(&input, &CsvOptions::default(), None);
    assert_eq!(info.format, InputFormat::Dbf);
    assert_eq!(info.columns.len(), 2);
    assert_eq!(table.objects.len(), 2);
}

#[test]
fn fixed_width_columns_and_rows() {
    let (_dir, input) = file("a.fwf", b"aaabb\n111  \n22233\n");
    let options = CsvOptions {
        fixed_widths: Some(Arc::new(FixedWidths::parse("3,2").expect("widths"))),
        ..Default::default()
    };
    let (info, table) = assert_table_parity(&input, &options, None);
    assert_eq!(info.format, InputFormat::Txt);
    assert_eq!(info.columns.len(), 2);
    assert_eq!(table.objects.len(), 2);
}
