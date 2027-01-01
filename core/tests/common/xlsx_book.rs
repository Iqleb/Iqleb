use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

const RELS: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#;

pub fn write_xlsx(dir: &Path, name: &str, rows: &str, shared: &[&str]) -> PathBuf {
    let sheet = Sheet {
        name: "Data",
        part: "xl/worksheets/sheet1.xml",
        rows: rows.to_string(),
    };
    write_sheets(dir, name, &[sheet], shared, &[])
}

pub struct Sheet<'a> {
    pub name: &'a str,
    pub part: &'a str,
    pub rows: String,
}

pub fn write_sheets(
    dir: &Path,
    name: &str,
    sheets: &[Sheet],
    shared: &[&str],
    extra: &[(&str, &str)],
) -> PathBuf {
    let path = dir.join(name);
    let mut zip = zip::ZipWriter::new(File::create(&path).expect("create workbook"));
    let options = zip::write::SimpleFileOptions::default();
    let listed: String = sheets
        .iter()
        .enumerate()
        .map(|(index, sheet)| {
            format!(
                r#"<sheet name="{}" sheetId="{}" r:id="rId{}"/>"#,
                sheet.name,
                index + 1,
                index + 10
            )
        })
        .collect();
    let workbook = format!(
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets>{listed}</sheets></workbook>"#
    );
    let mut relationships: String = sheets
        .iter()
        .enumerate()
        .map(|(index, sheet)| {
            format!(
                r#"<Relationship Id="rId{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="{}"/>"#,
                index + 10,
                sheet.part.trim_start_matches("xl/")
            )
        })
        .collect();
    relationships.push_str(r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/>"#);
    let items: String = shared
        .iter()
        .map(|text| format!("<si><t>{text}</t></si>"))
        .collect();
    let mut parts = vec![
        ("_rels/.rels".to_string(), RELS.to_string()),
        ("xl/workbook.xml".to_string(), workbook),
        (
            "xl/_rels/workbook.xml.rels".to_string(),
            format!(
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{relationships}</Relationships>"#
            ),
        ),
        (
            "xl/sharedStrings.xml".to_string(),
            format!(
                r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="{0}" uniqueCount="{0}">{items}</sst>"#,
                shared.len()
            ),
        ),
    ];
    for sheet in sheets {
        parts.push((
            sheet.part.to_string(),
            format!(
                r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>{}</sheetData></worksheet>"#,
                sheet.rows
            ),
        ));
    }
    parts.extend(
        extra
            .iter()
            .map(|(name, body)| (name.to_string(), body.to_string())),
    );
    for (entry, body) in parts {
        zip.start_file(entry, options).expect("start part");
        zip.write_all(body.as_bytes()).expect("write part");
    }
    zip.finish().expect("finish workbook");
    path
}
