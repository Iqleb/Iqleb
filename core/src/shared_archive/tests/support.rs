use super::*;

pub(super) const UNDER_THRESHOLD_SHEETS: [usize; 2] = [2, 63];

pub(super) fn parses_of(path: &Path) -> usize {
    count_in(&PARSES, path)
}

pub(super) fn table_parses_of(path: &Path) -> usize {
    count_in(&crate::read::excel::xlsx_stream::TABLE_PARSES, path)
}

pub(super) fn related_resolutions_of(path: &Path) -> usize {
    count_in(&crate::read::excel::xlsx_stream::RELATED_RESOLUTIONS, path)
}

pub(super) fn counted_for_sheet_jobs(
    sheets: usize,
    shared: bool,
    counted: fn(&Path) -> usize,
) -> usize {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.xlsx");
    write_sheets(&path, false, sheets);
    let _shared = shared.then(|| share_archives(std::slice::from_ref(&path)));
    for index in 1..=sheets {
        open_named_sheet(&path, index).unwrap();
    }
    counted(&path)
}

pub(super) const BOOK_STYLES: &str = r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><cellXfs count="2"><xf numFmtId="0"/><xf numFmtId="14"/></cellXfs></styleSheet>"#;

pub(super) fn write_styled_book(path: &Path, sheets: usize, styles: &[u8], strings: &[u8]) {
    let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let main = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let office = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let (workbook, links) = workbook_parts(
        sheets,
        &format!(
            r#"<Relationship Id="rId9998" Type="{office}/styles" Target="styles.xml"/><Relationship Id="rId9999" Type="{office}/sharedStrings" Target="sharedStrings.xml"/>"#
        ),
    );
    let mut parts: Vec<(String, Vec<u8>)> = vec![
        ("xl/workbook.xml".into(), workbook.into_bytes()),
        ("xl/_rels/workbook.xml.rels".into(), links.into_bytes()),
        ("xl/styles.xml".into(), styles.to_vec()),
        ("xl/sharedStrings.xml".into(), strings.to_vec()),
    ];
    for index in 1..=sheets {
        parts.push((
            format!("xl/worksheets/sheet{index}.xml"),
            format!(
                r#"<worksheet xmlns="{main}"><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="inlineStr"><is><t>k</t></is></c></row><row r="2"><c r="A2"><v>1</v></c><c r="B2" s="1"><v>{}</v></c></row></sheetData></worksheet>"#,
                45000 + index
            )
            .into_bytes(),
        ));
    }
    for (name, body) in parts {
        zip.start_file(name, options).unwrap();
        zip.write_all(&body).unwrap();
    }
    zip.finish().unwrap();
}

pub(super) fn strings_part(text: &str) -> String {
    format!(
        r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="1" uniqueCount="1"><si><t>{text}</t></si></sst>"#
    )
}

pub(super) fn fan_out_outputs(
    path: &Path,
    sheets: usize,
    shared: bool,
) -> Vec<Result<String, String>> {
    let _run = shared.then(|| {
        let mut run = share_archives(&[]);
        run.share_workbooks(std::slice::from_ref(&path.to_path_buf()));
        run
    });
    (1..=sheets)
        .map(|index| {
            open_named_sheet(path, index)
                .and_then(|source| {
                    source
                        .batches
                        .map(|batch| batch.map(|batch| format!("{batch:?}")))
                        .collect::<Result<String, _>>()
                })
                .map_err(|error| error.to_string())
        })
        .collect()
}
