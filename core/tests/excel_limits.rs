use crate::common;
use crate::excel_support::{hand_built_sheet, write_workbook_with_extras};

use common::write_file;
use iqleb_core::{convert, inspect, ConvertOptions, IqlebError, OutputFormat};
use rust_xlsxwriter::Workbook;
use std::path::{Path, PathBuf};

fn write_declared_bomb(path: &Path, uncompressed: u64) {
    let name = b"x";
    let mut buf: Vec<u8> = Vec::new();
    let le16 = |b: &mut Vec<u8>, v: u16| b.extend_from_slice(&v.to_le_bytes());
    let le32 = |b: &mut Vec<u8>, v: u32| b.extend_from_slice(&v.to_le_bytes());
    let le64 = |b: &mut Vec<u8>, v: u64| b.extend_from_slice(&v.to_le_bytes());
    let mut extra = Vec::new();
    le16(&mut extra, 0x0001);
    le16(&mut extra, 8);
    le64(&mut extra, uncompressed);

    le32(&mut buf, 0x0403_4b50);
    buf.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    le32(&mut buf, 0);
    le32(&mut buf, 0);
    le32(&mut buf, 0);
    le16(&mut buf, name.len() as u16);
    le16(&mut buf, 0);
    buf.extend_from_slice(name);

    let cd_offset = buf.len() as u32;
    le32(&mut buf, 0x0201_4b50);
    buf.extend_from_slice(&[20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    le32(&mut buf, 0);
    le32(&mut buf, 0);
    le32(&mut buf, u32::MAX);
    le16(&mut buf, name.len() as u16);
    le16(&mut buf, extra.len() as u16);
    le16(&mut buf, 0);
    buf.extend_from_slice(&[0, 0, 0, 0]);
    le32(&mut buf, 0);
    le32(&mut buf, 0);
    buf.extend_from_slice(name);
    buf.extend_from_slice(&extra);
    let cd_size = buf.len() as u32 - cd_offset;

    le32(&mut buf, 0x0605_4b50);
    buf.extend_from_slice(&[0, 0, 0, 0]);
    le16(&mut buf, 1);
    le16(&mut buf, 1);
    le32(&mut buf, cd_size);
    le32(&mut buf, cd_offset);
    le16(&mut buf, 0);

    std::fs::write(path, buf).unwrap();
}

#[test]
fn excel_decompression_bomb_is_rejected_before_inflating() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bomb.xlsx");
    write_declared_bomb(&path, u64::MAX);

    let err = inspect(&path, None).unwrap_err();
    match &err {
        IqlebError::DecompressionBomb { expanded, .. } => assert!(expanded.contains("PiB")),
        other => panic!("expected DecompressionBomb, got {other}"),
    }
    assert_eq!(err.kind(), "decompression-bomb");
    assert!(err.to_string().contains("expands to"));

    let output = dir.path().join("bomb.parquet");
    let bomb_err = convert(&path, &output, &ConvertOptions::default(), |_| {}).unwrap_err();
    assert!(matches!(bomb_err, IqlebError::DecompressionBomb { .. }));
    assert!(!output.exists());
}

#[test]
fn xlsx_output_row_cap_on_streaming_source_says_at_least() {
    use std::io::Write;

    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("big.csv");
    const ROWS: usize = 1_100_000;
    {
        let file = std::fs::File::create(&input).unwrap();
        let mut writer = std::io::BufWriter::new(file);
        writeln!(writer, "n").unwrap();
        for i in 0..ROWS {
            writeln!(writer, "{i}").unwrap();
        }
        writer.flush().unwrap();
    }

    let output = dir.path().join("big.xlsx");
    let options = ConvertOptions {
        to: OutputFormat::Xlsx,
        ..Default::default()
    };
    let err = convert(&input, &output, &options, |_| {}).unwrap_err();
    match &err {
        IqlebError::ExcelRowLimit { rows, at_least } => {
            assert!(
                *rows < ROWS as u64,
                "streaming guard should undercount: saw {rows}, file has {ROWS}"
            );
            assert!(at_least, "streaming path can't know the exact total");
        }
        other => panic!("expected ExcelRowLimit, got {other}"),
    }
    let message = err.to_string();
    assert!(
        message.contains("this file has at least"),
        "message should hedge with 'at least': {message}"
    );
    assert!(!output.exists(), "no partial output file should be left");
}

#[test]
fn excel_read_spans_multiple_batches() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tall.xlsx");
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.write_string(0, 0, "n").unwrap();
    for row in 1..=10_000u32 {
        sheet.write_number(row, 0, row as f64).unwrap();
    }
    workbook.save(&path).unwrap();

    let output = dir.path().join("tall.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let report = convert(&path, &output, &options, |_| {}).unwrap();
    assert_eq!(report.rows, 10_000);

    let text = std::fs::read_to_string(&output).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 10_001);
    assert_eq!(lines[0], "n");
    assert_eq!(lines[1], "1");
    assert_eq!(lines[8_192], "8192");
    assert_eq!(lines[8_193], "8193");
    assert_eq!(lines[10_000], "10000");
    let sum: u64 = lines[1..].iter().map(|l| l.parse::<u64>().unwrap()).sum();
    assert_eq!(sum, 50_005_000);
}

#[test]
fn inspect_of_a_tall_xlsx_returns_after_abandoning_the_batch_stream() {
    const DATA_ROWS: u32 = 5 * 8_192 + 1;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("inspect-tall.xlsx");
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.write_string(0, 0, "n").unwrap();
    for row in 1..=DATA_ROWS {
        sheet.write_number(row, 0, row as f64).unwrap();
    }
    workbook.save(&path).unwrap();

    let (tx, rx) = std::sync::mpsc::channel();
    let handle = std::thread::spawn(move || {
        let result = inspect(&path, None);
        let _ = tx.send(result);
        drop(dir);
    });

    let info = rx
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("inspect deadlocked while abandoning the pass-2 batch stream")
        .expect("the tall workbook should inspect successfully");
    assert_eq!(info.row_count, Some(u64::from(DATA_ROWS)));
    handle.join().unwrap();
}

fn csv_with_columns(dir: &Path, name: &str, width: usize) -> PathBuf {
    let header = (0..width)
        .map(|i| format!("c{i}"))
        .collect::<Vec<_>>()
        .join(",");
    let record = (0..width)
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join(",");
    write_file(dir, name, format!("{header}\n{record}\n"))
}

fn xlsx_options() -> ConvertOptions {
    ConvertOptions {
        to: OutputFormat::Xlsx,
        ..Default::default()
    }
}

#[test]
fn xlsx_names_the_column_record_and_length_of_an_overlong_cell() {
    let dir = tempfile::tempdir().unwrap();
    let mut jsonl = String::new();
    for id in 1..=5 {
        let notes = if id == 4 {
            "x".repeat(40_000)
        } else {
            "fine".into()
        };
        jsonl.push_str(&format!(
            "{{\"id\":{id},\"title\":\"item {id}\",\"notes\":\"{notes}\"}}\n"
        ));
    }
    let input = write_file(dir.path(), "long.jsonl", jsonl);
    let output = dir.path().join("long.xlsx");
    std::fs::write(&output, b"keep me").unwrap();
    let err = convert(&input, &output, &xlsx_options(), |_| {}).unwrap_err();
    assert_eq!(err.kind(), "excel-cell-length", "{err}");
    assert_eq!(
        err.fields(),
        vec![
            ("path", input.display().to_string()),
            ("column", "notes".to_string()),
            ("position", "3".to_string()),
            ("row", "4".to_string()),
            ("length", "40000".to_string()),
        ]
    );
    assert_eq!(std::fs::read(&output).unwrap(), b"keep me");
}

#[test]
fn xlsx_accepts_a_cell_of_exactly_32767_characters() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "fits.jsonl",
        format!("{{\"a\":\"{}\"}}\n", "é".repeat(32_767)),
    );
    let output = dir.path().join("fits.xlsx");
    convert(&input, &output, &xlsx_options(), |_| {}).unwrap();
    assert!(output.exists());
}

#[test]
fn xlsx_counts_characters_not_bytes_in_a_header_name() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "head.csv",
        format!("{}\n1\n", "h".repeat(32_768)),
    );
    let output = dir.path().join("head.xlsx");
    let err = convert(&input, &output, &xlsx_options(), |_| {}).unwrap_err();
    assert_eq!(err.kind(), "excel-cell-length", "{err}");
    assert_eq!(err.fields()[3], ("row", "0".to_string()));
    assert!(!output.exists());
}

#[test]
fn xlsx_refuses_more_than_16384_columns_naming_the_count() {
    let dir = tempfile::tempdir().unwrap();
    let input = csv_with_columns(dir.path(), "wide.csv", 16_385);
    let output = dir.path().join("wide.xlsx");
    std::fs::write(&output, b"keep me").unwrap();
    let err = convert(&input, &output, &xlsx_options(), |_| {}).unwrap_err();
    assert_eq!(err.kind(), "excel-column-limit", "{err}");
    assert_eq!(err.fields(), vec![("columns", "16385".to_string())]);
    assert_eq!(std::fs::read(&output).unwrap(), b"keep me");
}

#[test]
fn xlsx_refuses_a_too_wide_header_before_reading_a_ragged_row() {
    let dir = tempfile::tempdir().unwrap();
    let header = (0..16_385)
        .map(|i| format!("c{i}"))
        .collect::<Vec<_>>()
        .join(",");
    let input = write_file(dir.path(), "wide.csv", format!("{header}\n1\n"));
    let output = dir.path().join("wide.xlsx");
    let err = convert(&input, &output, &xlsx_options(), |_| {}).unwrap_err();
    assert_eq!(err.kind(), "excel-column-limit", "{err}");
    assert!(!output.exists());
}

#[test]
fn xlsx_accepts_exactly_16384_columns() {
    let dir = tempfile::tempdir().unwrap();
    let input = csv_with_columns(dir.path(), "fits.csv", 16_384);
    let output = dir.path().join("fits.xlsx");
    convert(&input, &output, &xlsx_options(), |_| {}).unwrap();
    assert!(output.exists());
}

fn write_int_parquet(path: &Path, rows: usize) {
    use arrow::array::{ArrayRef, Int64Array, RecordBatch};
    use parquet::arrow::ArrowWriter;
    use std::sync::Arc;

    let file = std::fs::File::create(path).unwrap();
    let chunk = Int64Array::from(vec![0i64; 65_536]);
    let batch = RecordBatch::try_from_iter(vec![("n", Arc::new(chunk) as ArrayRef)]).unwrap();
    let mut writer = ArrowWriter::try_new(file, batch.schema(), None).unwrap();
    for _ in 0..rows / 65_536 {
        writer.write(&batch).unwrap();
    }
    let rest = Int64Array::from(vec![0i64; rows % 65_536]);
    let rest = RecordBatch::try_from_iter(vec![("n", Arc::new(rest) as ArrayRef)]).unwrap();
    writer.write(&rest).unwrap();
    writer.close().unwrap();
}

#[test]
fn xlsx_output_accepts_the_largest_sheet_and_refuses_one_row_more_naming_the_header() {
    let dir = tempfile::tempdir().unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Xlsx,
        ..Default::default()
    };

    let fits = dir.path().join("fits.parquet");
    write_int_parquet(&fits, 1_048_575);
    convert(&fits, &dir.path().join("fits.xlsx"), &options, |_| {}).unwrap();

    let over = dir.path().join("over.parquet");
    write_int_parquet(&over, 1_048_576);
    let output = dir.path().join("over.xlsx");
    let err = convert(&over, &output, &options, |_| {}).unwrap_err();
    assert!(!output.exists(), "no partial output file should be left");
    assert_eq!(
        err.to_string(),
        "Excel sheets hold up to 1,048,576 rows including the header row, so at most 1,048,575 data rows; this file has 1,048,576 data rows. Continue on further .xlsx sheets (--split-rows on the command line), or convert to CSV or JSONL instead."
    );
    match err {
        IqlebError::ExcelRowLimit { rows, at_least } => {
            assert_eq!(rows, 1_048_576);
            assert!(!at_least);
        }
        other => panic!("expected ExcelRowLimit, got {other}"),
    }
}

#[test]
fn xlsx_streaming_row_limit_message_groups_digits_and_hedges() {
    let message = IqlebError::ExcelRowLimit {
        rows: 2_000_000,
        at_least: true,
    }
    .to_string();
    assert_eq!(
        message,
        "Excel sheets hold up to 1,048,576 rows including the header row, so at most 1,048,575 data rows; this file has at least 2,000,000 data rows. Continue on further .xlsx sheets (--split-rows on the command line), or convert to CSV or JSONL instead."
    );
}

fn arrow_batch_rows(book: &Path, dir: &Path) -> Vec<usize> {
    let output = dir.join("out.arrow");
    let options = ConvertOptions {
        to: OutputFormat::Arrow,
        ..Default::default()
    };
    convert(book, &output, &options, |_| {}).unwrap();
    let file = std::fs::File::open(&output).unwrap();
    arrow::ipc::reader::FileReader::try_new(file, None)
        .unwrap()
        .map(|batch| batch.unwrap().num_rows())
        .collect()
}

fn text_cell_row(row: u32, column: &str, text: &str) -> String {
    format!(r#"<row r="{row}"><c r="{column}{row}" t="inlineStr"><is><t>{text}</t></is></c></row>"#)
}

#[test]
fn a_narrow_table_in_the_last_column_is_sized_by_its_width_not_its_position() {
    let dir = tempfile::tempdir().unwrap();
    let rows: String = (1..=300)
        .map(|row| text_cell_row(row, "XFD", "v"))
        .collect();
    let book = write_workbook_with_extras(
        dir.path(),
        "far_column",
        &hand_built_sheet("", &rows),
        None,
        None,
        None,
    );
    assert_eq!(arrow_batch_rows(&book, dir.path()), [299]);
}

#[test]
fn rows_far_apart_in_the_last_column_are_not_refused_as_an_oversized_extent() {
    let dir = tempfile::tempdir().unwrap();
    let rows = text_cell_row(1, "XFD", "h") + &text_cell_row(40_000, "XFD", "v");
    let book = write_workbook_with_extras(
        dir.path(),
        "far_rows",
        &hand_built_sheet("", &rows),
        None,
        None,
        None,
    );
    let batches = arrow_batch_rows(&book, dir.path());
    assert_eq!(batches.iter().sum::<usize>(), 39_999);
}

fn padded(open: &str, close: &str, length: usize) -> String {
    let filler = " ".repeat(length - open.len() - close.len());
    format!("{open}{filler}{close}")
}

fn inspect_with_part(
    styles_len: Option<usize>,
    strings_len: Option<usize>,
) -> Result<(), IqlebError> {
    const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let dir = tempfile::tempdir().unwrap();
    let styles = styles_len.map(|length| {
        padded(
            &format!(r#"<styleSheet xmlns="{MAIN}">"#),
            "</styleSheet>",
            length,
        )
    });
    let strings = strings_len.map(|length| {
        padded(
            &format!(r#"<sst xmlns="{MAIN}"><si><t>a</t></si>"#),
            "</sst>",
            length,
        )
    });
    let book = write_workbook_with_extras(
        dir.path(),
        "padded",
        &hand_built_sheet("", &text_cell_row(1, "A", "h")),
        styles.as_deref(),
        strings.as_deref(),
        None,
    );
    let alone = inspect(&book, None).map(drop);
    let mut shared = iqleb_core::share_archives(&[]);
    shared.share_workbooks(std::slice::from_ref(&book));
    assert_eq!(
        inspect(&book, None).err().map(|error| error.to_string()),
        alone.as_ref().err().map(ToString::to_string)
    );
    alone
}

#[test]
fn a_style_sheet_of_exactly_the_limit_is_read_and_one_byte_more_is_refused() {
    const LIMIT: usize = 16 * 1024 * 1024;
    inspect_with_part(Some(LIMIT), None).unwrap();
    let error = inspect_with_part(Some(LIMIT + 1), None).unwrap_err();
    assert!(error.to_string().contains("xl/styles.xml"), "{error}");
}

#[test]
fn a_text_table_of_exactly_the_limit_is_read_and_one_byte_more_is_refused() {
    const LIMIT: usize = 64 * 1024 * 1024;
    inspect_with_part(None, Some(LIMIT)).unwrap();
    let error = inspect_with_part(None, Some(LIMIT + 1)).unwrap_err();
    assert!(error.to_string().contains("text table"), "{error}");
}

#[test]
fn rows_of_long_text_are_batched_by_half_the_batch_byte_limit() {
    const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let dir = tempfile::tempdir().unwrap();
    let strings = format!(
        r#"<sst xmlns="{MAIN}"><si><t>{}</t></si></sst>"#,
        "x".repeat(1024 * 1024)
    );
    let mut rows = text_cell_row(1, "A", "h");
    for row in 2..=41 {
        rows.push_str(&format!(
            r#"<row r="{row}"><c r="A{row}" t="s"><v>0</v></c></row>"#
        ));
    }
    let book = write_workbook_with_extras(
        dir.path(),
        "long_text",
        &hand_built_sheet("", &rows),
        None,
        Some(&strings),
        None,
    );
    assert_eq!(arrow_batch_rows(&book, dir.path()), [32, 8]);
}

fn declare_uncompressed_size(book: &Path, part_prefix: &str, size: u32) {
    let mut bytes = std::fs::read(book).unwrap();
    let mut patched = 0;
    for at in 0..bytes.len() - 46 {
        if bytes[at..at + 4] == *b"PK\x01\x02"
            && bytes[at + 46..].starts_with(part_prefix.as_bytes())
        {
            bytes[at + 24..at + 28].copy_from_slice(&size.to_le_bytes());
            patched += 1;
        }
    }
    assert!(patched > 0, "{part_prefix}");
    std::fs::write(book, bytes).unwrap();
}

#[test]
fn parts_the_workbook_never_names_still_count_toward_the_expansion_limit() {
    let dir = tempfile::tempdir().unwrap();
    let book = write_workbook_with_extras(
        dir.path(),
        "unnamed",
        &hand_built_sheet("", &text_cell_row(1, "A", "h")),
        None,
        None,
        None,
    );
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&book)
        .unwrap();
    let mut zip = zip::ZipWriter::new_append(file).unwrap();
    for part in 0..9 {
        zip.start_file(
            format!("junk{part}.bin"),
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
    }
    zip.finish().unwrap();
    declare_uncompressed_size(&book, "junk", u32::MAX - 1);
    let error = inspect(&book, None).unwrap_err();
    assert!(
        matches!(error, IqlebError::DecompressionBomb { .. }),
        "{error}"
    );
}

#[test]
fn a_style_sheet_or_text_table_declaring_an_impossible_size_is_damaged() {
    const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let styles = format!(r#"<styleSheet xmlns="{MAIN}"></styleSheet>"#);
    let strings = format!(r#"<sst xmlns="{MAIN}"><si><t>a</t></si></sst>"#);
    for part in ["xl/styles.xml", "xl/sharedStrings.xml"] {
        let dir = tempfile::tempdir().unwrap();
        let book = write_workbook_with_extras(
            dir.path(),
            "overstated",
            &hand_built_sheet("", &text_cell_row(1, "A", "h")),
            Some(&styles),
            Some(&strings),
            None,
        );
        declare_uncompressed_size(&book, part, 1 << 27);
        let alone = inspect(&book, None).unwrap_err();
        let mut shared = iqleb_core::share_archives(&[]);
        shared.share_workbooks(std::slice::from_ref(&book));
        let together = inspect(&book, None).unwrap_err();
        assert!(
            matches!(together, IqlebError::ReadFailed { .. }),
            "{part}: {together:?}"
        );
        for error in [alone.to_string(), together.to_string()] {
            assert!(error.ends_with("it is probably damaged"), "{part}: {error}");
        }
    }
}

#[test]
fn rows_of_long_date_typed_text_are_batched_by_half_the_batch_byte_limit() {
    let text = "a".repeat(1024 * 1024);
    let rows: String = text_cell_row(1, "A", "h")
        + &text_cell_row(2, "A", "x")
        + &(3..=42)
            .map(|row| format!(r#"<row r="{row}"><c r="A{row}" t="d"><v>{text}</v></c></row>"#))
            .collect::<String>();
    let dir = tempfile::tempdir().unwrap();
    let book = write_workbook_with_extras(
        dir.path(),
        "long-dates",
        &hand_built_sheet("", &rows),
        None,
        None,
        None,
    );
    assert_eq!(arrow_batch_rows(&book, dir.path()), [33, 8]);
}
