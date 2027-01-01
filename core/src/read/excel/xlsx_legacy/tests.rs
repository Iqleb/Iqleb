use std::io::Write;
use std::path::Path;

use calamine::{open_workbook, CellErrorType, Data, Reader, Xlsx};

use super::{check, CHARGED_TEXT};
use crate::read::dimensions::XLS_TEXT_COPIES;

const RELATIONSHIPS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PACKAGE: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const SEED: u64 = 0x5EED;
const LENGTH: usize = 64;

fn letters(state: &mut u64) -> Vec<u8> {
    (0..LENGTH)
        .map(|_| {
            *state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            b'a' + ((*state >> 33) % 26) as u8
        })
        .collect()
}

fn text(state: &mut u64) -> String {
    String::from_utf8(letters(state)).unwrap()
}

fn encoded(state: &mut u64) -> String {
    letters(state)
        .into_iter()
        .map(|letter| format!("_x00{letter:02X}_"))
        .collect()
}

fn row_cells(state: &mut u64) -> String {
    [
        r#"<c t="s"><v>0</v></c>"#.to_string(),
        format!(r#"<c t="inlineStr"><is><t>{}</t></is></c>"#, text(state)),
        format!(r#"<c t="inlineStr"><is><t>{}</t></is></c>"#, encoded(state)),
        format!(
            r#"<c t="inlineStr"><is><r><t>{}</t></r><r><t>{}</t></r></is></c>"#,
            encoded(state),
            text(state)
        ),
        format!(r#"<c t="str"><v>{}</v></c>"#, text(state)),
        format!(r#"<c t="str"><v>{}</v></c>"#, encoded(state)),
        format!(r#"<c t="d"><v>2024-01-01T00:00:00.{}</v></c>"#, text(state)),
        format!(r#"<c t="e"><v>{}</v></c>"#, text(state)),
        format!("<c><v>{}</v></c>", text(state)),
    ]
    .concat()
}

fn xlsx_family(path: &Path, rows: usize) {
    let mut state = SEED;
    let shared = text(&mut state);
    let sheet: String = (0..rows)
        .map(|_| format!("<row>{}</row>", row_cells(&mut state)))
        .collect();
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
                r#"<workbook xmlns="{MAIN}" xmlns:r="{RELATIONSHIPS}"><sheets><sheet name="S" sheetId="1" r:id="rId1"/></sheets></workbook>"#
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
            format!(r#"<worksheet xmlns="{MAIN}"><sheetData>{sheet}</sheetData></worksheet>"#),
        ),
        (
            "xl/sharedStrings.xml",
            format!(r#"<sst xmlns="{MAIN}"><si><t>{shared}</t></si></sst>"#),
        ),
    ] {
        package
            .start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        package.write_all(body.as_bytes()).unwrap();
    }
    package.finish().unwrap();
}

fn charged_and_held(rows: usize) -> (u64, u64) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("family.xlsx");
    xlsx_family(&path, rows);
    let mut workbook: Xlsx<_> = open_workbook(&path).unwrap();
    check(&path, &mut workbook, "S", u64::MAX).unwrap();
    let held = workbook
        .worksheet_range("S")
        .unwrap()
        .used_cells()
        .map(|(_, _, value)| match value {
            Data::String(text)
            | Data::DateTimeIso(text)
            | Data::Error(CellErrorType::Other(text)) => {
                text.capacity() as u64 + text.len() as u64 * (XLS_TEXT_COPIES - 1)
            }
            other => panic!("unexpected cell {other:?}"),
        })
        .sum();
    (CHARGED_TEXT.get(), held)
}

#[test]
fn the_charge_covers_the_text_that_loading_keeps() {
    let (small, small_held) = charged_and_held(32);
    let (large, large_held) = charged_and_held(8 * 32);
    assert!(small >= small_held, "{small} < {small_held}");
    assert!(large >= large_held, "{large} < {large_held}");
    assert_eq!(large, 8 * small);
}
