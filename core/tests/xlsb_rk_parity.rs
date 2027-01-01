use crate::xlsb_short_records::{
    full, record, row, short, to_csv, wide, workbook_parts, write_parts,
};
use std::path::{Path, PathBuf};

const CELL_RK: u16 = 0x02;
const CELL_REAL: u16 = 0x05;
const SHORT_RK: u16 = 0x0D;
const VALUES: [i32; 8] = [0, 1, 59, 60, 61, 365, 43831, -5];
const TOKENS: [&str; 14] = [
    "", "0", "0.00", "d", "m", "s", "[h]", "[mm]", "[mmm]", "A/P", "a", "\"d\"", "\\d", "/",
];
const NAMED: [&str; 28] = [
    "A/P0",
    "0A/P",
    "000A/P",
    "#[$€-2]A/P",
    "A/P#,##0",
    "General(]/",
    "e?General0.00/0.00",
    "[h]:mm:ss",
    "[mm]:ss",
    "[ss]",
    "[hh]:mm",
    "yyyy-mm-dd",
    "\"d\"0",
    "\\d0",
    "0.00",
    "#,##0",
    "General",
    "[Red]0;[Blue]0",
    "h:mm AM/PM",
    "m/d/yyyy",
    "[$-409]d-mmm-yy",
    "0 \"days\"",
    "",
    "_d0",
    "*d0",
    "0;d",
    "[Red]d",
    "0.0E+00",
];

fn styles(code: &str) -> Vec<u8> {
    let mut out = record(0x267, &1u32.to_le_bytes());
    let mut fmt = 164u16.to_le_bytes().to_vec();
    fmt.extend(wide(code));
    out.extend(record(0x2C, &fmt));
    out.extend(record(0x268, &[]));
    out.extend(record(0x269, &2u32.to_le_bytes()));
    for format in [0u16, 164] {
        let mut xf = 0u16.to_le_bytes().to_vec();
        xf.extend(format.to_le_bytes());
        xf.extend([0u8; 8]);
        out.extend(record(0x2F, &xf));
    }
    out.extend(record(0x26A, &[]));
    out
}

fn workbook(dir: &Path, name: &str, code: &str, cell: impl Fn(i32) -> Vec<u8>) -> PathBuf {
    let mut sheet_data = vec![row(0), record(0x06, &full(0, 0, &wide("v")))];
    for (index, value) in VALUES.iter().enumerate() {
        sheet_data.push(row(index as u32 + 1));
        sheet_data.push(cell(*value));
    }
    let mut parts = workbook_parts(&sheet_data);
    parts[2].1 = styles(code);
    write_parts(dir, name, parts)
}

fn rk_body(value: i32) -> [u8; 4] {
    ((value << 2) | 2).to_le_bytes()
}

fn all_codes() -> Vec<String> {
    let mut codes: Vec<String> = NAMED.iter().map(|code| code.to_string()).collect();
    for first in TOKENS {
        for second in TOKENS {
            codes.push(format!("{first}{second}"));
        }
    }
    codes
}

#[test]
fn a_whole_number_rk_cell_reads_like_the_same_real_cell_for_every_custom_format() {
    let codes = all_codes();
    assert!(codes.len() >= 150);
    let dir = tempfile::tempdir().unwrap();
    let mut mismatches = Vec::new();
    for code in &codes {
        let real = to_csv(&workbook(dir.path(), "real.xlsb", code, |value| {
            record(CELL_REAL, &full(0, 1, &f64::from(value).to_le_bytes()))
        }));
        let full_rk = to_csv(&workbook(dir.path(), "rk.xlsb", code, |value| {
            record(CELL_RK, &full(0, 1, &rk_body(value)))
        }));
        let short_rk = to_csv(&workbook(dir.path(), "short.xlsb", code, |value| {
            record(SHORT_RK, &short(1, &rk_body(value)))
        }));
        if real != full_rk || real != short_rk {
            mismatches.push(code.clone());
        }
    }
    assert_eq!(mismatches, Vec::<String>::new());
}
