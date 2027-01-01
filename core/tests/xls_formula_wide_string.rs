use super::xls_formula_string_continue::{label, read, record, write_workbook, Sheet};
use crate::common::csv_text::sheet_csv;
use crate::xls_alternate_record_ids::formula_at;
use iqleb_core::SheetSelector;
use std::path::{Path, PathBuf};

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn literal(text: &str, wide: bool) -> Vec<u8> {
    let units = units(text);
    let mut out = vec![0x17, units.len() as u8, u8::from(wide)];
    for unit in units {
        if wide {
            out.extend(unit.to_le_bytes());
        } else {
            out.push(unit as u8);
        }
    }
    out
}

fn wide(text: &str) -> Vec<u8> {
    literal(text, true)
}

fn narrow(text: &str) -> Vec<u8> {
    literal(text, false)
}

fn reference(row: u16, column: u16) -> Vec<u8> {
    let mut out = vec![0x44];
    out.extend(row.to_le_bytes());
    out.extend(column.to_le_bytes());
    out
}

fn function(index: u16) -> Vec<u8> {
    let mut out = vec![0x41];
    out.extend(index.to_le_bytes());
    out
}

fn tokens(parts: &[Vec<u8>]) -> Vec<u8> {
    parts.concat()
}

fn result(text: &str) -> Vec<u8> {
    let units = units(text);
    let is_wide = units.iter().any(|unit| *unit > 0xFF);
    let mut body = (units.len() as u16).to_le_bytes().to_vec();
    body.push(u8::from(is_wide));
    for unit in units {
        if is_wide {
            body.extend(unit.to_le_bytes());
        } else {
            body.push(unit as u8);
        }
    }
    record(0x0207, &body)
}

fn formula(row: u16, rgce: &[u8], declared: usize) -> Vec<u8> {
    let text = f64::from_bits(0xFFFF_0000_0000_0000);
    formula_at(0x0006, row, 0, text, declared as u16, rgce)
}

fn cells(rows: &[(Vec<u8>, &str)]) -> Vec<Vec<u8>> {
    let mut cells = vec![label(0, 0, "f"), label(0, 1, "tag")];
    for (index, (rgce, cached)) in rows.iter().enumerate() {
        let row = index as u16 + 1;
        cells.push([formula(row, rgce, rgce.len()), result(cached)].concat());
        cells.push(label(row, 1, &format!("tag{index}")));
    }
    cells
}

fn convert_rows(rows: &[(Vec<u8>, &str)]) -> Vec<(String, String)> {
    let dir = tempfile::tempdir().unwrap();
    let path = raw_workbook(dir.path(), cells(rows));
    read(&path, SheetSelector::Index(0))
}

fn expect(rows: &[(Vec<u8>, &str)]) {
    let got: Vec<String> = convert_rows(rows).into_iter().map(|row| row.0).collect();
    let want: Vec<&str> = rows.iter().map(|row| row.1).collect();
    assert_eq!(got, want);
}

fn raw_workbook(dir: &Path, cells: Vec<Vec<u8>>) -> PathBuf {
    let sheet = Sheet {
        name: "Data",
        visibility: 0,
        cells,
    };
    write_workbook(dir, &[sheet])
}

#[test]
fn a_wide_literal_of_two_emoji_keeps_its_cached_text() {
    expect(&[(wide("😀😀"), "😀😀")]);
}

#[test]
fn a_wide_literal_inside_len_keeps_its_cached_number() {
    expect(&[(tokens(&[wide("é😀🔴中"), function(32)]), "4")]);
}

#[test]
fn a_wide_literal_after_a_latin_letter_keeps_its_cached_text() {
    expect(&[(wide("a😀"), "a😀"), (wide("b😀bbb"), "b😀bbb")]);
}

#[test]
fn a_mixed_script_literal_keeps_its_cached_text() {
    expect(&[(wide("bдé文béa"), "bдé文béa")]);
}

#[test]
fn a_wide_literal_at_the_start_middle_and_end_of_the_tokens_is_skipped() {
    let concat = vec![0x08];
    expect(&[
        (
            tokens(&[wide("😀😀"), reference(1, 0), concat.clone()]),
            "x",
        ),
        (
            tokens(&[reference(1, 0), wide("😀😀"), concat.clone()]),
            "y",
        ),
        (
            tokens(&[
                reference(1, 0),
                narrow("a"),
                concat.clone(),
                wide("😀😀"),
                concat.clone(),
            ]),
            "z",
        ),
        (
            tokens(&[
                wide("中中"),
                wide("😀😀"),
                concat.clone(),
                wide("🔴🔴"),
                concat,
            ]),
            "w",
        ),
    ]);
}

#[test]
fn a_wide_literal_behind_operands_that_contain_the_string_token_byte_is_skipped() {
    let concat = vec![0x08];
    let integer = vec![0x1E, 0x17, 0x00];
    let number = vec![0x1F, 0x17, 0x17, 0x17, 0x17, 0x17, 0x17, 0x17, 0x17];
    let row = reference(0x0017, 0x0017);
    let area = vec![0x45, 0x17, 0, 0x17, 0, 0x17, 0, 0x17, 0];
    expect(&[
        (tokens(&[integer, wide("😀"), concat.clone()]), "a"),
        (tokens(&[number, wide("😀"), concat.clone()]), "b"),
        (tokens(&[row, wide("😀"), concat.clone()]), "c"),
        (tokens(&[area, wide("😀"), concat]), "d"),
    ]);
}

#[test]
fn a_wide_literal_in_an_if_with_attribute_tokens_is_skipped() {
    let mut if_attr = vec![0x19, 0x02];
    if_attr.extend(5u16.to_le_bytes());
    let mut goto_attr = vec![0x19, 0x08];
    goto_attr.extend(3u16.to_le_bytes());
    let mut choose = vec![0x19, 0x04];
    choose.extend(1u16.to_le_bytes());
    choose.extend([0, 0, 0, 0]);
    let if_function = vec![0x42, 3, 1, 0];
    expect(&[
        (
            tokens(&[
                reference(1, 0),
                vec![0x1E, 5, 0],
                vec![0x0C],
                if_attr,
                wide("🔴 high"),
                goto_attr.clone(),
                wide("🟢 low"),
                goto_attr,
                if_function,
            ]),
            "🔴 high",
        ),
        (tokens(&[choose, wide("😀")]), "😀"),
    ]);
}

#[test]
fn wide_literals_of_zero_and_the_longest_length_are_skipped() {
    let longest = "中".repeat(255);
    let mut empty = vec![0x17, 0, 1];
    empty.extend(narrow("a"));
    expect(&[
        (wide(&longest), longest.as_str()),
        (empty, "a"),
        (tokens(&[wide(""), narrow("b"), vec![0x08]]), "b"),
    ]);
}

#[test]
fn a_latin_1_literal_is_read_as_before() {
    expect(&[
        (narrow("é"), "é"),
        (narrow(""), ""),
        (narrow(&"x".repeat(255)), "x".repeat(255).as_str()),
        (tokens(&[reference(1, 0), narrow("é"), vec![0x08]]), "q"),
    ]);
}

#[test]
fn formulas_without_a_sizable_token_walk_are_left_alone() {
    expect(&[(vec![0x18, 1, 2, 3, 4, 5], "kept"), (vec![0x00], "kept2")]);
}

#[test]
fn a_formula_record_shorter_than_its_declared_token_length_is_converted() {
    let dir = tempfile::tempdir().unwrap();
    let mut cells = cells(&[]);
    cells.push(formula(1, &wide("😀😀"), 200));
    let path = raw_workbook(dir.path(), cells);
    assert!(sheet_csv(&path, Some(SheetSelector::Index(0))).is_ok());
}

fn token_prefixes() -> Vec<Vec<u8>> {
    let int = vec![0x1E, 5, 0];
    let mut prefixes = vec![
        vec![0x01, 0, 0, 0, 0],
        vec![0x1C, 0x07],
        vec![0x1D, 1],
        int.clone(),
        vec![0x1F, 1, 2, 3, 4, 5, 6, 7, 8],
        vec![0x20, 1, 2, 3, 4, 5, 6, 7],
        vec![0x19, 0x01, 1, 0],
        vec![0x19, 0x04, 0, 0, 0, 0, 0, 0],
        vec![0x19, 0x04, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    ];
    for class in [0x00, 0x20, 0x40] {
        for (ptg, size) in [
            (0x23, 4),
            (0x24, 4),
            (0x25, 8),
            (0x2A, 4),
            (0x2B, 8),
            (0x39, 6),
            (0x3A, 6),
            (0x3B, 10),
            (0x3C, 6),
            (0x3D, 10),
        ] {
            let mut token = vec![ptg + class];
            token.extend(vec![1; size]);
            prefixes.push(token);
        }
    }
    for ptg in [0x12, 0x13, 0x14, 0x15, 0x16] {
        prefixes.push([int.clone(), vec![ptg]].concat());
    }
    prefixes
}

#[test]
fn a_wide_literal_behind_every_sized_token_kind_is_skipped() {
    let rows: Vec<(Vec<u8>, &str)> = token_prefixes()
        .into_iter()
        .map(|prefix| (tokens(&[prefix, wide("😀😀")]), "ok"))
        .collect();
    expect(&rows);
}

#[test]
fn a_wide_literal_in_a_formula_with_a_long_token_list_is_skipped() {
    let mut rgce = Vec::new();
    for _ in 0..100 {
        rgce.extend([0x1E, 5, 0]);
    }
    rgce.extend(wide("😀😀"));
    expect(&[(rgce, "long")]);
}
