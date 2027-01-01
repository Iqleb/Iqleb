use std::path::Path;

use iqleb_core::{convert, inspect, ConvertOptions, OutputFormat, SheetSelector};

use crate::common::xlsx_book::{write_sheets, Sheet};

const CENTRAL_HEADER: [u8; 4] = [0x50, 0x4b, 0x01, 0x02];
const DECLARED_UNCOMPRESSED_AT: usize = 24;
const ROWS: &str = r#"<row r="1"><c r="A1" t="inlineStr"><is><t>h</t></is></c></row><row r="2"><c r="A2" t="inlineStr"><is><t>v</t></is></c></row>"#;

fn declare_uncompressed(book: &Path, part: &str, bytes: u32) {
    let mut data = std::fs::read(book).unwrap();
    let mut at = 0;
    while let Some(found) = data[at..]
        .windows(4)
        .position(|window| window == CENTRAL_HEADER)
    {
        let header = at + found;
        let name_len = u16::from_le_bytes([data[header + 28], data[header + 29]]) as usize;
        if &data[header + 46..header + 46 + name_len] == part.as_bytes() {
            data[header + DECLARED_UNCOMPRESSED_AT..header + DECLARED_UNCOMPRESSED_AT + 4]
                .copy_from_slice(&bytes.to_le_bytes());
            std::fs::write(book, data).unwrap();
            return;
        }
        at = header + 4;
    }
    panic!("part not found");
}

fn sheet<'a>(name: &'a str, part: &'a str) -> Sheet<'a> {
    Sheet {
        name,
        part,
        rows: ROWS.to_string(),
    }
}

fn book(dir: &Path, name: &str, parts: &[&str], extra: &[(&str, &str)]) -> std::path::PathBuf {
    let sheets: Vec<Sheet> = parts
        .iter()
        .enumerate()
        .map(|(index, part)| sheet(["One", "Two", "Three"][index], part))
        .collect();
    write_sheets(dir, name, &sheets, &[], extra)
}

fn assert_bomb_naming(book: &Path, selector: Option<&SheetSelector>, part: &str) {
    let err = inspect(book, selector).unwrap_err();
    assert_eq!(err.kind(), "decompression-bomb", "{err}");
    assert!(err.to_string().contains(part), "{err}");
    assert!(
        err.to_string().contains(&book.display().to_string()),
        "{err}"
    );
    let output = book.with_extension("csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        sheet: selector.cloned(),
        ..Default::default()
    };
    let err = convert(book, &output, &options, |_| {}).unwrap_err();
    assert_eq!(err.kind(), "decompression-bomb");
    assert!(!output.exists());
}

#[test]
fn a_sheet_part_declaring_far_more_than_its_size_allows_is_refused_before_inflating() {
    let dir = tempfile::tempdir().unwrap();
    let path = book(
        dir.path(),
        "inflated.xlsx",
        &["xl/worksheets/sheet1.xml"],
        &[],
    );
    declare_uncompressed(&path, "xl/worksheets/sheet1.xml", 3_000_000_000);
    assert_bomb_naming(&path, None, "xl/worksheets/sheet1.xml");
}

#[test]
fn a_sheet_part_declaring_less_than_the_floor_converts() {
    let dir = tempfile::tempdir().unwrap();
    let path = book(
        dir.path(),
        "declared.xlsx",
        &["xl/worksheets/sheet1.xml"],
        &[],
    );
    declare_uncompressed(&path, "xl/worksheets/sheet1.xml", 1_000_000_000);
    inspect(&path, None).unwrap();
}

#[test]
fn sheets_each_under_the_ceiling_are_refused_together_for_every_selection() {
    let dir = tempfile::tempdir().unwrap();
    let parts = [
        "xl/worksheets/sheet1.xml",
        "xl/worksheets/sheet2.xml",
        "xl/worksheets/sheet3.xml",
    ];
    let within = book(dir.path(), "within.xlsx", &parts, &[]);
    for part in parts {
        declare_uncompressed(&within, part, 300_000_000);
    }
    inspect(&within, None).unwrap();
    inspect(&within, Some(&SheetSelector::Name("Three".into()))).unwrap();
    let over = book(dir.path(), "over.xlsx", &parts, &[]);
    for part in parts {
        declare_uncompressed(&over, part, 400_000_000);
    }
    assert_bomb_naming(&over, None, "xl/worksheets/sheet");
    assert_bomb_naming(
        &over,
        Some(&SheetSelector::Name("Three".into())),
        "xl/worksheets/sheet",
    );
}

#[test]
fn parts_the_conversion_never_inflates_are_not_counted() {
    let dir = tempfile::tempdir().unwrap();
    let extra = [
        ("docProps/app.xml", "<Properties/>"),
        ("xl/theme/theme1.xml", "<theme/>"),
        ("[Content_Types].xml", "<Types/>"),
        ("xl/media/image1.bin", "x"),
    ];
    let path = book(
        dir.path(),
        "extra.xlsx",
        &["xl/worksheets/sheet1.xml"],
        &extra,
    );
    for (part, _) in extra {
        declare_uncompressed(&path, part, 3_000_000_000);
    }
    inspect(&path, None).unwrap();
}

#[test]
fn a_part_named_with_the_words_of_another_sentence_is_still_a_bomb() {
    let dir = tempfile::tempdir().unwrap();
    let part = "xl/worksheets/needs more memory to convert.xml";
    let path = book(dir.path(), "named.xlsx", &[part], &[]);
    declare_uncompressed(&path, part, 3_000_000_000);
    assert_bomb_naming(&path, None, "needs more memory to convert");
}

#[test]
fn a_valid_workbook_with_trailing_bytes_and_a_multibyte_part_name_converts() {
    let dir = tempfile::tempdir().unwrap();
    let path = book(
        dir.path(),
        "trailing.xlsx",
        &["xl/worksheets/café.xml"],
        &[],
    );
    let mut bytes = std::fs::read(&path).unwrap();
    bytes.extend_from_slice(b"trailing bytes");
    std::fs::write(&path, bytes).unwrap();
    inspect(&path, None).unwrap();
}

#[test]
fn the_shared_strings_and_styles_parts_count_towards_the_workbook_total() {
    let dir = tempfile::tempdir().unwrap();
    let styles = [("xl/styles.xml", "<styleSheet/>")];
    for part in ["xl/sharedStrings.xml", "xl/styles.xml"] {
        let path = book(
            dir.path(),
            &format!("{}.xlsx", part.replace('/', "_")),
            &["xl/worksheets/sheet1.xml"],
            &styles,
        );
        declare_uncompressed(&path, part, 1_500_000_000);
        assert_bomb_naming(&path, None, part);
    }
}
