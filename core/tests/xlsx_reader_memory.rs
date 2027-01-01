use std::io::Write;
use std::path::Path;
use std::process::Command;

use iqleb_core::{convert, ConvertOptions, OutputFormat};

const CHILD_PATH: &str = "IQLEB_XLSX_READER_MEMORY_CHILD";
const CHILD_TEST: &str = "xlsx_reader_memory::conversion_child";
const RELATIONSHIPS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PACKAGE: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";

#[test]
fn conversion_child() {
    let Some(input) = std::env::var_os(CHILD_PATH) else {
        return;
    };
    let input = Path::new(&input);
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    if let Err(error) = convert(input, &input.with_extension("csv"), &options, |_| {}) {
        println!("refused: {}: {error}", error.kind());
    }
}

fn convert_family(rows: &str, text: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("family.xlsx");
    write_family(&input, rows, text);
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", CHILD_TEST, "--nocapture"])
        .env(CHILD_PATH, &input)
        .env("IQLEB_MEMORY_BUDGET_MB", "128")
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(output.status.success(), "{log}");
    assert_eq!(
        input.with_extension("csv").exists(),
        !log.contains("refused:")
    );
    log
}

fn write_family(path: &Path, rows: &str, text: &str) {
    let mut package = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    for (name, body) in [
        (
            "_rels/.rels",
            format!(
                r#"<Relationships xmlns="{PACKAGE}"><Relationship Id="rId1" Type="{RELATIONSHIPS}/officeDocument" Target="xl/workbook.xml"/></Relationships>"#
            ),
        ),
        (
            "xl/workbook.xml",
            format!(
                r#"<workbook xmlns="{MAIN}" xmlns:r="{RELATIONSHIPS}"><sheet name="S" sheetId="1" r:id="rId1"/></workbook>"#
            ),
        ),
        (
            "xl/_rels/workbook.xml.rels",
            format!(
                r#"<Relationships xmlns="{PACKAGE}"><Relationship Id="rId1" Type="{RELATIONSHIPS}/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="{RELATIONSHIPS}/sharedStrings" Target="sharedStrings.xml"/></Relationships>"#
            ),
        ),
        (
            "xl/worksheets/sheet1.xml",
            format!(r#"<worksheet xmlns="{MAIN}"><sheetData>{rows}</sheetData></worksheet>"#),
        ),
        (
            "xl/sharedStrings.xml",
            format!(r#"<sst xmlns="{MAIN}"><si><t>{text}</t></si></sst>"#),
        ),
    ] {
        package
            .start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        package.write_all(body.as_bytes()).unwrap();
    }
    package.finish().unwrap();
}

fn assert_only_the_larger_is_refused(family: impl Fn(usize) -> String, n: usize) {
    let small = family(n);
    assert!(!small.contains("refused:"), "{small}");
    let large = family(8 * n);
    assert!(large.contains("the 128.0 MiB safety limit"), "{large}");
}

#[test]
fn the_used_range_is_charged() {
    let family = |rows: usize| {
        let last = r#"<c r="CV"#;
        convert_family(
            &format!(
                r#"<row r="1"><c r="A1"><v>1</v></c>{last}1"><v>2</v></c></row><row r="{rows}">{last}{rows}"><v>3</v></c></row>"#
            ),
            "x",
        )
    };
    assert_only_the_larger_is_refused(family, 2_000);
}

fn text_family(cells: usize, cell: &str) -> String {
    let rows: String = (2..cells + 2)
        .map(|row| format!(r#"<row r="{row}">{cell}</row>"#))
        .collect();
    convert_family(
        &format!(r#"<row r="1"><c r="A1"><v>1</v></c></row>{rows}"#),
        &"x".repeat(100_000),
    )
}

#[test]
fn the_shared_text_of_the_cells_is_charged() {
    let family = |cells| text_family(cells, r#"<c t="s"><v>0</v></c>"#);
    assert_only_the_larger_is_refused(family, 50);
}

#[test]
fn the_inline_text_of_the_cells_is_charged() {
    let cell = format!(
        r#"<c t="inlineStr"><is><t>{}</t></is></c>"#,
        "x".repeat(100_000)
    );
    assert_only_the_larger_is_refused(|cells| text_family(cells, &cell), 50);
}

#[test]
fn the_date_text_of_the_cells_is_charged() {
    let cell = format!(
        r#"<c t="d"><v>2024-01-01T00:00:00.{}</v></c>"#,
        "1".repeat(100_000)
    );
    assert_only_the_larger_is_refused(|cells| text_family(cells, &cell), 50);
}

#[test]
fn the_error_text_of_the_cells_is_charged() {
    let cell = format!(r#"<c t="e"><v>{}</v></c>"#, "x".repeat(100_000));
    assert_only_the_larger_is_refused(|cells| text_family(cells, &cell), 50);
}

#[test]
fn the_stored_cells_are_charged() {
    let family = |cells: usize| {
        let cells = r#"<c r="A2"><v>1</v></c>"#.repeat(cells);
        convert_family(
            &format!(r#"<row r="1"><c r="A1"><v>1</v></c></row><row r="2">{cells}</row>"#),
            "x",
        )
    };
    assert_only_the_larger_is_refused(family, 180_000);
}
