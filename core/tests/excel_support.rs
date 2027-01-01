pub(super) use crate::common::dirs::names as directory_entries;
use iqleb_core::{convert, ConvertOptions, OutputFormat};
use rust_xlsxwriter::{Format, Workbook};
use std::path::{Path, PathBuf};

pub(super) fn write_hand_built_workbook(dir: &Path, name: &str, sheet_xml: &str) -> PathBuf {
    write_workbook_with_extras(dir, name, sheet_xml, None, None, None)
}

pub(super) fn hand_built_sheet(dimension: &str, rows: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  {dimension}
  <sheetData>{rows}</sheetData>
</worksheet>"#
    )
}

pub(super) fn write_workbook_with_extras(
    dir: &Path,
    name: &str,
    sheet_xml: &str,
    styles_xml: Option<&str>,
    shared_strings_xml: Option<&str>,
    workbook_xml: Option<&str>,
) -> PathBuf {
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    const DEFAULT_WORKBOOK: &str = r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sales" sheetId="1" r:id="rId1"/></sheets></workbook>"#;

    let path = dir.join(format!("{name}.xlsx"));
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    let mut parts: Vec<(&str, &str)> = vec![
        (
            "_rels/.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#,
        ),
        ("xl/workbook.xml", workbook_xml.unwrap_or(DEFAULT_WORKBOOK)),
        (
            "xl/_rels/workbook.xml.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#,
        ),
        ("xl/worksheets/sheet1.xml", sheet_xml),
    ];
    if let Some(styles) = styles_xml {
        parts.push(("xl/styles.xml", styles));
    }
    if let Some(shared) = shared_strings_xml {
        parts.push(("xl/sharedStrings.xml", shared));
    }
    for (entry, body) in parts {
        zip.start_file(entry, opts).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    path
}

pub(super) fn jsonl_of(book: &Path, dir: &Path) -> Vec<String> {
    let output = dir.join("out.jsonl");
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    convert(book, &output, &options, |_| {}).unwrap();
    std::fs::read_to_string(&output)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect()
}

pub(super) fn write_formatted_numbers(
    dir: &Path,
    name: &str,
    format: &str,
    values: &[f64],
) -> PathBuf {
    let path = dir.join(name);
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.write_string(0, 0, "d").unwrap();
    let format = Format::new().set_num_format(format);
    for (row, value) in values.iter().enumerate() {
        sheet
            .write_number_with_format(row as u32 + 1, 0, *value, &format)
            .unwrap();
    }
    workbook.save(&path).unwrap();
    path
}

pub(super) const DATE_AND_TIME_STYLES: &str = r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <cellXfs count="2"><xf numFmtId="14" fontId="0" fillId="0" borderId="0"/><xf numFmtId="20" fontId="0" fillId="0" borderId="0"/></cellXfs>
</styleSheet>"#;
