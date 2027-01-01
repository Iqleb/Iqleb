use super::excel_support::{
    hand_built_sheet, jsonl_of, write_hand_built_workbook, write_workbook_with_extras,
};
use std::io::Write;
use std::path::{Path, PathBuf};

const STYLES: &str = r#"<style:style style:name="Sup" style:family="text"><style:text-properties style:text-position="super 58%"/></style:style><style:style style:name="Up" style:family="text"><style:text-properties style:text-position="33% 58%"/></style:style><style:style style:name="Flat" style:family="text"><style:text-properties style:text-position="0% 100%"/></style:style><style:style style:name="Sub" style:family="text"><style:text-properties style:text-position="sub 58%"/></style:style><style:style style:name="Low" style:family="text"><style:text-properties style:text-position="-33% 58%"/></style:style><style:style style:name="Bold" style:family="text"><style:text-properties fo:font-weight="bold"/></style:style><style:style style:name="Cell" style:family="table-cell"><style:text-properties style:text-position="super 58%"/></style:style>"#;

fn ods(dir: &Path, cells: &[&str]) -> PathBuf {
    let rows: String = cells
        .iter()
        .map(|cell| {
            format!(
                r#"<table:table-row><table:table-cell office:value-type="string"><text:p>{cell}</text:p></table:table-cell></table:table-row>"#
            )
        })
        .collect();
    let content = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.3"><office:automatic-styles>{STYLES}</office:automatic-styles><office:body><office:spreadsheet><table:table table:name="S">{rows}</table:table></office:spreadsheet></office:body></office:document-content>"#
    );
    let path = dir.join("book.ods");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, part) in [
        ("mimetype", "application/vnd.oasis.opendocument.spreadsheet"),
        (
            "META-INF/manifest.xml",
            r#"<?xml version="1.0" encoding="UTF-8"?><manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"><manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.spreadsheet"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/></manifest:manifest>"#,
        ),
        ("content.xml", &content),
    ] {
        zip.start_file(name, stored).unwrap();
        zip.write_all(part.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    path
}

fn run(position: &str, text: &str) -> String {
    format!(r#"<r><rPr><vertAlign val="{position}"/></rPr><t>{text}</t></r>"#)
}

fn xlsx_rows(cells: &[String]) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let rows: String = cells
        .iter()
        .enumerate()
        .map(|(index, cell)| {
            let row = index + 1;
            format!(r#"<row r="{row}"><c r="A{row}" t="inlineStr"><is>{cell}</is></c></row>"#)
        })
        .collect();
    let book = write_hand_built_workbook(dir.path(), "book", &hand_built_sheet("", &rows));
    jsonl_of(&book, dir.path())
}

#[test]
fn an_xlsx_superscript_run_reads_as_superscript_characters() {
    let plain = |text: &str| format!("<r><t>{text}</t></r>");
    assert_eq!(
        xlsx_rows(&[
            plain("Area (m") + &run("superscript", "2") + &plain(")"),
            plain("10") + &run("superscript", "3"),
            plain("10") + &run("superscript", "-3") + &plain("5"),
            plain("10") + r#"<r><rPr><vertAlign val="superscript"></vertAlign></rPr><t>4</t></r>"#,
        ]),
        [
            r#"{"Area (m²)":"10³"}"#,
            r#"{"Area (m²)":"10⁻³5"}"#,
            r#"{"Area (m²)":"10⁴"}"#
        ]
    );
}

#[test]
fn a_shared_string_keeps_its_superscript_beside_phonetic_text() {
    let dir = tempfile::tempdir().unwrap();
    let cell = |row: u32, index: u32| {
        format!(r#"<row r="{row}"><c r="A{row}" t="s"><v>{index}</v></c></row>"#)
    };
    let shared = format!(
        r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><si><t>v</t></si><si><r><t>10</t></r><rPh sb="0" eb="2"><t>juu</t></rPh>{}<r><t> m</t></r></si></sst>"#,
        run("superscript", "3")
    );
    let book = write_workbook_with_extras(
        dir.path(),
        "book",
        &hand_built_sheet("", &(cell(1, 0) + &cell(2, 1) + &cell(3, 1))),
        None,
        Some(&shared),
        None,
    );
    assert_eq!(jsonl_of(&book, dir.path()), [r#"{"v":"10³ m"}"#; 2]);
}

#[test]
fn other_xlsx_runs_stay_plain() {
    let plain = |text: &str| format!("<r><t>{text}</t></r>");
    assert_eq!(
        xlsx_rows(&[
            plain("v"),
            plain("1") + &run("superscript", "st"),
            plain("H") + &run("subscript", "2") + &plain("O"),
            plain("10") + &run("baseline", "3"),
            run("superscript", "3"),
        ]),
        [
            r#"{"v":"1st"}"#,
            r#"{"v":"H2O"}"#,
            r#"{"v":"103"}"#,
            r#"{"v":"3"}"#
        ]
    );
}

#[test]
fn an_ods_superscript_span_reads_as_superscript_characters() {
    let dir = tempfile::tempdir().unwrap();
    let book = ods(
        dir.path(),
        &[
            r#"Area (m<text:span text:style-name="Sup">2</text:span>)"#,
            r#"10<text:span text:style-name="Sup">3</text:span>"#,
            r#"10<text:span text:style-name="Up">3</text:span>5"#,
            r#"10<text:span text:style-name="Sup">3<text:span text:style-name="Bold">4</text:span><text:span text:style-name="Flat">5</text:span></text:span>6"#,
        ],
    );
    assert_eq!(
        jsonl_of(&book, dir.path()),
        [
            r#"{"Area (m²)":"10³"}"#,
            r#"{"Area (m²)":"10³5"}"#,
            r#"{"Area (m²)":"10³⁴56"}"#
        ]
    );
}

#[test]
fn other_ods_spans_stay_plain() {
    let dir = tempfile::tempdir().unwrap();
    let book = ods(
        dir.path(),
        &[
            "v",
            r#"1<text:span text:style-name="Sup">st</text:span>"#,
            r#"H<text:span text:style-name="Sub">2</text:span>O"#,
            r#"H<text:span text:style-name="Low">2</text:span>O"#,
            r#"10<text:span text:style-name="Cell">3</text:span>"#,
            r#"<text:span text:style-name="Sup">3</text:span>"#,
        ],
    );
    assert_eq!(
        jsonl_of(&book, dir.path()),
        [
            r#"{"v":"1st"}"#,
            r#"{"v":"H2O"}"#,
            r#"{"v":"H2O"}"#,
            r#"{"v":"103"}"#,
            r#"{"v":"3"}"#
        ]
    );
}

#[test]
fn runs_saved_by_libreoffice_keep_their_superscripts() {
    let fixtures =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/superscript-libreoffice");
    for name in ["runs.ods", "runs.xlsx"] {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            jsonl_of(&fixtures.join(name), dir.path()),
            [
                r#"{"Area (m²)":"10³"}"#,
                r#"{"Area (m²)":"1st"}"#,
                r#"{"Area (m²)":"H2O"}"#,
                r#"{"Area (m²)":"10⁻³ m"}"#,
            ],
            "{name}"
        );
    }
}
