use super::*;

pub(super) fn write_xlsx_with(dir: &Path, sheet_xml: &str, extra: &[(&str, &str)]) -> PathBuf {
    let path = dir.join("book.xlsx");
    let file = File::create(&path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let parts = [
        (
            "_rels/.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#,
        ),
        (
            "xl/workbook.xml",
            r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sales" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
        ),
        (
            "xl/_rels/workbook.xml.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#,
        ),
        ("xl/worksheets/sheet1.xml", sheet_xml),
    ];
    for (entry, body) in parts.into_iter().chain(extra.iter().copied()) {
        zip.start_file(entry, opts).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    path
}

pub(super) fn sheet(rows: &str) -> String {
    format!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>{rows}</sheetData></worksheet>"#
    )
}

pub(super) fn inline_body(rows: u64) -> String {
    let mut text = r#"<row r="1"><c r="A1" t="inlineStr"><is><t>h</t></is></c></row>"#.to_string();
    for row in 2..=rows + 1 {
        text.push_str(&format!(
            r#"<row r="{row}"><c r="A{row}" t="inlineStr"><is><t>v</t></is></c></row>"#
        ));
    }
    sheet(&text)
}

pub(super) const TEST_SHARED_STRINGS_LIMIT: u64 = 64 * 1024 * 1024;

pub(super) fn resolved(part: &[u8]) -> Result<Vec<String>, IqlebError> {
    let table = read_shared_strings_bounded(
        std::io::Cursor::new(part.to_vec()),
        part.len() as u64,
        TEST_SHARED_STRINGS_LIMIT,
    )?;
    let mut reader = table.reader(&crate::read::excel::shared_strings::UNCOUNTED, u64::MAX, 0);
    Ok((0..).map_while(|i| reader.resolve(i).ok()).collect())
}
