use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use iqleb_core::{convert, ConvertOptions, OutputFormat};

static SERIAL: Mutex<()> = Mutex::new(());

const BATCH_LIMIT_ENV: &str = "IQLEB_XLSX_TEST_BATCH_LIMIT";
const CONVERSION_LIMIT_ENV: &str = "IQLEB_XLSX_TEST_CONVERSION_LIMIT";

struct Family(u64);

impl Family {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn between(&mut self, low: usize, high: usize) -> usize {
        low + (self.next() % (high - low + 1) as u64) as usize
    }

    fn word(&mut self, length: usize) -> String {
        (0..length)
            .map(|_| char::from(b'a' + (self.next() % 26) as u8))
            .collect()
    }
}

fn column(index: usize) -> String {
    let mut name = String::new();
    let mut n = index + 1;
    while n > 0 {
        name.insert(0, char::from(b'A' + ((n - 1) % 26) as u8));
        n = (n - 1) / 26;
    }
    name
}

fn header(columns: usize) -> String {
    let cells: String = (0..columns)
        .map(|c| {
            format!(
                r#"<c r="{}1" t="inlineStr"><is><t>h{c}</t></is></c>"#,
                column(c)
            )
        })
        .collect();
    format!(r#"<row r="1">{cells}</row>"#)
}

fn date_text_rows(seed: u64, rows: usize, columns: usize, text: usize) -> String {
    let mut family = Family(seed);
    let mut out = header(columns);
    for row in 2..rows + 2 {
        let _ = write!(out, r#"<row r="{row}">"#);
        for c in 0..columns {
            let length = family.between(text, text + 8);
            let body = family.word(length);
            let _ = write!(out, r#"<c r="{}{row}" t="d"><v>{body}</v></c>"#, column(c));
        }
        out.push_str("</row>");
    }
    out
}

fn string_rows(seed: u64, rows: usize, columns: usize, text: usize) -> String {
    let mut family = Family(seed);
    let mut out = header(columns);
    for row in 2..rows + 2 {
        let _ = write!(out, r#"<row r="{row}">"#);
        for c in 0..columns {
            let length = family.between(text, text + 8);
            let body = family.word(length);
            let _ = write!(
                out,
                r#"<c r="{}{row}" t="str"><v>{body}</v></c>"#,
                column(c)
            );
        }
        out.push_str("</row>");
    }
    out
}

fn number_rows(seed: u64, rows: usize, columns: usize) -> String {
    let mut family = Family(seed);
    let mut out = header(columns);
    for row in 2..rows + 2 {
        let _ = write!(out, r#"<row r="{row}">"#);
        for c in 0..columns {
            let _ = write!(
                out,
                r#"<c r="{}{row}"><v>{}</v></c>"#,
                column(c),
                family.next() % 1000
            );
        }
        out.push_str("</row>");
    }
    out
}

fn write_workbook(dir: &Path, rows: &str) -> PathBuf {
    write_workbook_with_strings(dir, rows, &[])
}

fn write_workbook_with_strings(dir: &Path, rows: &str, strings: &[&str]) -> PathBuf {
    let path = dir.join("family.xlsx");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    let shared_rel = if strings.is_empty() {
        String::new()
    } else {
        r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/>"#.to_string()
    };
    let items: String = strings
        .iter()
        .map(|text| format!("<si><t>{text}</t></si>"))
        .collect();
    let mut parts = vec![
        ("_rels/.rels", r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#.to_string()),
        ("xl/workbook.xml", r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>"#.to_string()),
        ("xl/_rels/workbook.xml.rels", format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>{shared_rel}</Relationships>"#)),
        ("xl/worksheets/sheet1.xml", format!(r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>{rows}</sheetData></worksheet>"#)),
    ];
    if !strings.is_empty() {
        parts.push((
            "xl/sharedStrings.xml",
            format!(
                r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="{0}" uniqueCount="{0}">{items}</sst>"#,
                strings.len()
            ),
        ));
    }
    for (name, body) in parts {
        zip.start_file(name, options).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    path
}

fn to_csv(book: &Path) -> Result<(), iqleb_core::IqlebError> {
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    convert(book, &book.with_extension("csv"), &options, |_| {}).map(|_| ())
}

fn convert_with(book: &Path, batch: Option<usize>, conversion: Option<u64>) -> Result<(), String> {
    let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
    for (name, value) in [
        (BATCH_LIMIT_ENV, batch.map(|v| v.to_string())),
        (CONVERSION_LIMIT_ENV, conversion.map(|v| v.to_string())),
    ] {
        match value {
            Some(value) => std::env::set_var(name, value),
            None => std::env::remove_var(name),
        }
    }
    let result = to_csv(book);
    std::env::remove_var(BATCH_LIMIT_ENV);
    std::env::remove_var(CONVERSION_LIMIT_ENV);
    result.map_err(|error| {
        let message = error.to_string();
        assert!(message.contains("family.xlsx"), "{message}");
        error.kind().to_string()
    })
}

#[test]
fn date_typed_text_is_refused_by_the_per_row_text_charge() {
    let dir = tempfile::tempdir().unwrap();
    let book = write_workbook(dir.path(), &date_text_rows(7, 4, 8, 600));
    assert_eq!(
        convert_with(&book, Some(2_000), None),
        Err("needs-memory".into())
    );
}

#[test]
fn text_spread_over_many_rows_is_refused_by_the_conversion_charge() {
    let dir = tempfile::tempdir().unwrap();
    let book = write_workbook(dir.path(), &string_rows(11, 400, 4, 200));
    assert_eq!(
        convert_with(&book, None, Some(1_000_000)),
        Err("needs-memory".into())
    );
}

#[test]
fn cells_spread_over_many_rows_are_refused_by_the_conversion_charge() {
    let dir = tempfile::tempdir().unwrap();
    let book = write_workbook(dir.path(), &number_rows(13, 2_000, 10));
    assert_eq!(
        convert_with(&book, None, Some(1_000_000)),
        Err("needs-memory".into())
    );
}

#[test]
fn the_shared_strings_table_is_charged_to_the_conversion() {
    let dir = tempfile::tempdir().unwrap();
    let rows = format!(
        "{}{}",
        header(1),
        r#"<row r="2"><c r="A2" t="s"><v>0</v></c></row>"#
    );
    let book = write_workbook_with_strings(dir.path(), &rows, &["a"]);
    assert_eq!(
        convert_with(&book, None, Some(1_000_000)),
        Err("needs-memory".into())
    );
    assert_eq!(convert_with(&book, None, Some(2_000_000)), Ok(()));
}

#[test]
fn a_workbook_without_a_shared_strings_table_is_not_charged_for_one() {
    let dir = tempfile::tempdir().unwrap();
    let book = write_workbook(dir.path(), &number_rows(17, 10, 2));
    assert_eq!(convert_with(&book, None, Some(1_000_000)), Ok(()));
}
