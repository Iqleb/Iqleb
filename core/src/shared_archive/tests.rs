use super::*;
use crate::format::{InputFormat, SheetSelector};
use std::io::Write;
const SHEETS: usize = 40;
fn write_workbook(path: &Path, utf16: bool) {
    write_sheets(path, utf16, SHEETS);
}
fn workbook_parts(sheets: usize, other_links: &str) -> (String, String) {
    let main = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let rels = "http://schemas.openxmlformats.org/package/2006/relationships";
    let office = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let mut workbook = format!(r#"<workbook xmlns="{main}" xmlns:r="{office}"><sheets>"#);
    let mut links = format!(r#"<Relationships xmlns="{rels}">"#);
    for index in 1..=sheets {
        workbook += &format!(r#"<sheet name="S{index}" sheetId="{index}" r:id="rId{index}"/>"#);
        links += &format!(
            r#"<Relationship Id="rId{index}" Type="{office}/worksheet" Target="worksheets/sheet{index}.xml"/>"#
        );
    }
    workbook += "</sheets></workbook>";
    (workbook, format!("{links}{other_links}</Relationships>"))
}
pub(super) fn write_sheets(path: &Path, utf16: bool, sheets: usize) {
    let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
    let part = |text: String| -> Vec<u8> {
        if utf16 {
            [0xFF, 0xFE]
                .into_iter()
                .chain(text.encode_utf16().flat_map(u16::to_le_bytes))
                .collect()
        } else {
            text.into_bytes()
        }
    };
    let options = zip::write::SimpleFileOptions::default();
    let main = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let (workbook, links) = workbook_parts(sheets, "");
    zip.start_file("xl/workbook.xml", options).unwrap();
    zip.write_all(&part(workbook)).unwrap();
    zip.start_file("xl/sharedStrings.xml", options).unwrap();
    zip.write_all(&part(format!(
        r#"<sst xmlns="{main}" count="1" uniqueCount="1"><si><t>x</t></si></sst>"#
    )))
    .unwrap();
    zip.start_file("xl/_rels/workbook.xml.rels", options)
        .unwrap();
    zip.write_all(&part(links)).unwrap();
    for index in 1..=sheets {
        zip.start_file(format!("xl/worksheets/sheet{index}.xml"), options)
            .unwrap();
        zip.write_all(&part(format!(
            r#"<worksheet xmlns="{main}"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>h</t></is></c></row><row r="2"><c r="A2"><v>{index}</v></c></row></sheetData></worksheet>"#
        )))
        .unwrap();
    }
    zip.finish().unwrap();
}
pub(super) fn count_in(log: &Mutex<Vec<PathBuf>>, path: &Path) -> usize {
    log.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .filter(|logged| *logged == path)
        .count()
}
pub(super) fn probes_of(path: &Path) -> usize {
    count_in(&crate::read::excel::utf8_parts::PROBES, path)
}
pub(super) fn open_sheet(
    path: &Path,
    format: InputFormat,
    selector: SheetSelector,
) -> Result<crate::read::BatchSource, crate::IqlebError> {
    crate::read::excel::open_by_content(
        path,
        format,
        Some(&selector),
        &crate::cancel::ConversionCancellation::new(),
    )
}
fn open_named_sheet(
    path: &Path,
    index: usize,
) -> Result<crate::read::BatchSource, crate::IqlebError> {
    let sheet = SheetSelector::Name(format!("S{index}"));
    open_sheet(path, InputFormat::Xlsx, sheet)
}
pub(super) fn books_probed_once(dir: &Path, books: usize) -> usize {
    let paths: Vec<PathBuf> = (0..books)
        .map(|index| {
            let path = dir.join(format!("book{index}.xlsx"));
            write_sheets(&path, true, 2);
            crate::read::excel::sheets_by_content(&path, InputFormat::Xlsx).unwrap();
            open_named_sheet(&path, 1).unwrap();
            path
        })
        .collect();
    paths.iter().filter(|path| probes_of(path) == 1).count()
}

mod fan_out_parsing;
mod legacy_loads;
mod oversized_parts;
mod sheet_job_setup;
mod styles_part;
mod support;
mod utf16_probes;
mod workbook_parsing;
mod xls_sheet_index;
