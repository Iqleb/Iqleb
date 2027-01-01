use super::support::*;

const CELL_BLANK: u16 = 0x01;
const CELL_ERROR: u16 = 0x03;
const FMLA_ERROR: u16 = 0x0B;
const SHORT_BLANK: u16 = 0x0C;
const SHORT_ERROR: u16 = 0x0E;
const SHORT_BOOL: u16 = 0x0F;
const SHORT_ISST: u16 = 0x12;
const CELL_RSTRING: u16 = 0x3E;

#[test]
fn every_short_record_type_is_read_in_the_column_after_the_previous_cell() {
    let mut cells = header_row();
    cells.extend([
        row(1),
        record(CELL_RK, &full(0, 0, &rk_integer(1))),
        record(SHORT_ST, &short(0, &wide("x"))),
        record(SHORT_BOOL, &short(0, &[1])),
        record(SHORT_REAL, &short(DATE_STYLE, &45292.0f64.to_le_bytes())),
        record(SHORT_REAL, &short(0, &2.5f64.to_le_bytes())),
        record(SHORT_RK, &short(0, &rk_integer(7))),
        record(SHORT_ERROR, &short(0, &[0x07])),
        record(SHORT_ISST, &short(0, &0u32.to_le_bytes())),
        row(2),
        record(CELL_RK, &full(0, 0, &rk_integer(2))),
        record(SHORT_BLANK, &short(0, &[])),
        record(SHORT_BOOL, &short(0, &[0])),
        record(SHORT_BLANK, &short(0, &[])),
        record(SHORT_RK, &short(0, &((250u32 << 2) | 3).to_le_bytes())),
        record(SHORT_RK, &short(0, &0x3FE0_0000u32.to_le_bytes())),
        record(SHORT_ERROR, &short(0, &[0x2A])),
        record(SHORT_ISST, &short(0, &1u32.to_le_bytes())),
        row(4),
        record(SHORT_RK, &short(0, &rk_integer(3))),
        record(CELL_ST, &full(1, 0, &wide("mix"))),
        record(SHORT_BOOL, &short(0, &[1])),
        record(CELL_BLANK, &full(3, 0, &[])),
        record(SHORT_REAL, &short(0, &9.0f64.to_le_bytes())),
        record(CELL_RK, &full(7, 0, &rk_integer(5))),
    ]);
    let dir = tempfile::tempdir().unwrap();
    let csv = to_csv(&write_xlsb(dir.path(), "short.xlsb", &cells));
    assert_eq!(
        csv,
        "id,name,flag,when,amount,rk,err,sst\n\
         1,x,true,2024-01-01,2.5,7.0,,alpha\n\
         2,,false,,2.5,0.5,,beta\n\
         ,,,,,,,\n\
         3,mix,true,,9.0,,,5\n"
    );
}

#[test]
fn a_formula_error_cell_and_a_rich_string_cell_are_read_not_skipped() {
    let mut rich = vec![0u8];
    rich.extend(wide("rich"));
    let mut cells = vec![
        row(0),
        record(CELL_ST, &full(0, 0, &wide("a"))),
        record(SHORT_ST, &short(0, &wide("b"))),
        record(SHORT_ST, &short(0, &wide("c"))),
        row(1),
        record(CELL_RSTRING, &full(0, 0, &rich)),
        record(SHORT_ST, &short(0, &wide("kept"))),
        record(FMLA_ERROR, &full(2, 0, &[0x07, 0, 0, 0, 0, 0, 0])),
    ];
    cells.push(row(2));
    cells.push(record(CELL_ERROR, &full(0, 0, &[0x2A])));
    cells.push(record(SHORT_ST, &short(0, &wide("tail"))));
    cells.push(record(SHORT_ST, &short(0, &wide("end"))));
    let dir = tempfile::tempdir().unwrap();
    let csv = to_csv(&write_xlsb(dir.path(), "kinds.xlsb", &cells));
    assert_eq!(csv, "a,b,c\nrich,kept,\n,tail,end\n");
}

#[test]
fn a_truncated_short_record_is_refused_not_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let mut cells = header_row();
    cells.push(row(1));
    cells.push(vec![SHORT_ST as u8, 40, 0, 0]);
    let input = write_xlsb(dir.path(), "truncated.xlsb", &cells);
    assert!(conversion_error(&input).contains("the Excel reader could not decode this file"));
}

#[test]
fn an_undersized_short_record_is_refused_not_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let mut cells = header_row();
    cells.push(row(1));
    cells.push(record(SHORT_ST, &[0, 0]));
    let input = write_xlsb(dir.path(), "undersized.xlsb", &cells);
    assert!(conversion_error(&input).contains("the Excel reader could not decode this file"));
}

#[test]
fn unknown_error_codes_read_as_null_in_every_error_record() {
    let cells = vec![
        row(0),
        record(CELL_ST, &full(0, 0, &wide("a"))),
        record(SHORT_ST, &short(0, &wide("b"))),
        record(SHORT_ST, &short(0, &wide("c"))),
        record(SHORT_ST, &short(0, &wide("d"))),
        row(1),
        record(CELL_ERROR, &full(0, 0, &[0x2C])),
        record(SHORT_ERROR, &short(0, &[0xFF])),
        record(FMLA_ERROR, &full(2, 0, &[0x2D, 0, 0, 0, 0, 0, 0])),
        record(SHORT_ST, &short(0, &wide("ok"))),
        row(2),
        record(CELL_ERROR, &full(0, 0, &[0x07])),
        record(SHORT_ERROR, &short(0, &[0x2C])),
        record(FMLA_ERROR, &full(2, 0, &[0xFF, 0, 0, 0, 0, 0, 0])),
        record(SHORT_ST, &short(0, &wide("end"))),
    ];
    let dir = tempfile::tempdir().unwrap();
    let csv = to_csv(&write_xlsb(dir.path(), "errors.xlsb", &cells));
    assert_eq!(csv, "a,b,c,d\n,,,ok\n,,,end\n");
}

#[test]
fn a_malformed_part_outside_the_worksheets_folder_does_not_refuse_the_workbook() {
    let mut parts = workbook_parts(&[
        row(0),
        record(CELL_ST, &full(0, 0, &wide("a"))),
        row(1),
        record(CELL_RK, &full(0, 0, &rk_integer(4))),
    ]);
    parts.push(("xl/extra.bin", vec![0x81, 0x01, 0x11, 0x20, 0x00]));
    let dir = tempfile::tempdir().unwrap();
    let csv = to_csv(&write_parts(dir.path(), "extra.xlsb", parts));
    assert_eq!(csv, "a\n4\n");
}

#[test]
fn a_workbook_without_short_records_is_converted_unchanged() {
    let cells = vec![
        row(0),
        record(CELL_ST, &full(0, 0, &wide("a"))),
        record(CELL_ST, &full(1, 0, &wide("b"))),
        row(1),
        record(CELL_RK, &full(0, 0, &rk_integer(4))),
        record(CELL_REAL, &full(1, 0, &1.5f64.to_le_bytes())),
    ];
    let dir = tempfile::tempdir().unwrap();
    let csv = to_csv(&write_xlsb(dir.path(), "full.xlsb", &cells));
    assert_eq!(csv, "a,b\n4,1.5\n");
}

const FMLA_STRING: u16 = 0x08;
const BOM: &str = "\u{feff}";
const SWAPPED: &str = "\u{fffe}";

fn marked_texts() -> Vec<String> {
    vec![
        BOM.into(),
        SWAPPED.into(),
        format!("{BOM}a"),
        format!("{SWAPPED}a"),
        format!("{BOM}{BOM}{BOM}"),
        format!("a{BOM}b"),
    ]
}

#[test]
fn text_cells_of_every_string_record_keep_a_leading_byte_order_mark() {
    let texts = marked_texts();
    let mut cells = vec![
        row(0),
        record(CELL_ST, &full(0, 0, &wide(&format!("{BOM}h")))),
        record(SHORT_ST, &short(0, &wide(&format!("{SWAPPED}i")))),
        record(SHORT_ST, &short(0, &wide(&format!("{BOM}j")))),
        record(SHORT_ST, &short(0, &wide(&format!("{SWAPPED}k")))),
    ];
    for (index, text) in texts.iter().enumerate() {
        let mut rich = vec![0u8];
        rich.extend(wide(text));
        cells.extend([
            row(index as u32 + 1),
            record(CELL_ST, &full(0, 0, &wide(text))),
            record(SHORT_ISST, &short(0, &(index as u32).to_le_bytes())),
            record(CELL_RSTRING, &full(2, 0, &rich)),
            record(FMLA_STRING, &full(3, 0, &wide(text))),
        ]);
    }
    cells.extend([
        row(texts.len() as u32 + 1),
        record(CELL_ST, &full(0, 0, &wide("plain"))),
        record(SHORT_ISST, &short(0, &2u32.to_le_bytes())),
    ]);
    let mut parts = workbook_parts(&cells);
    let mut strings = record(0x9F, &[6, 0, 0, 0, 6, 0, 0, 0]);
    for text in &texts {
        let mut item = vec![0u8];
        item.extend(wide(text));
        strings.extend(record(0x13, &item));
    }
    parts[3].1 = strings;
    let dir = tempfile::tempdir().unwrap();
    let csv = to_csv(&write_parts(dir.path(), "marks.xlsb", parts));
    let mut expected = format!("\"{BOM}h\",{SWAPPED}i,{BOM}j,{SWAPPED}k\n");
    for text in &texts {
        expected.push_str(&format!("{text},{text},{text},{text}\n"));
    }
    expected.push_str(&format!("plain,{BOM}a,,\n"));
    assert_eq!(csv, expected);
}
