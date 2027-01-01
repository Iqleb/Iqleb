pub(super) use crate::common::csv_text::csv_text as convert_to_csv_result;
use iqleb_core::sheet_names;
use std::path::{Path, PathBuf};

pub(super) const WORKBOOK_WITH_ONE_SHEET: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sales" sheetId="1" r:id="rId1"/></sheets></workbook>"#;

pub(super) const OFFICE_DOCUMENT: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";

pub(super) const REL_BASE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

#[derive(Clone, Copy, Default)]
pub(super) struct Quirks {
    pub(super) chart_sheet: bool,
    pub(super) date1904: bool,
    pub(super) decoy_styles: bool,
    pub(super) later_styles: bool,
    pub(super) fractional_time: bool,
}

pub(super) struct Layout<'a> {
    pub(super) office: &'a str,
    pub(super) workbook: &'a str,
    pub(super) strings_target: Option<&'a str>,
    pub(super) strings: &'a str,
    pub(super) styles_target: Option<&'a str>,
    pub(super) styles: &'a str,
    pub(super) quirks: Quirks,
}

pub(super) const CONVENTIONAL: Layout = Layout {
    office: "xl/workbook.xml",
    workbook: "xl/workbook.xml",
    strings_target: Some("sharedStrings.xml"),
    strings: "xl/sharedStrings.xml",
    styles_target: Some("styles.xml"),
    styles: "xl/styles.xml",
    quirks: Quirks {
        chart_sheet: false,
        date1904: false,
        decoy_styles: false,
        later_styles: false,
        fractional_time: false,
    },
};

pub(super) fn write_layout(dir: &Path, name: &str, layout: &Layout, far_cell: bool) -> PathBuf {
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    let path = dir.join(format!("{name}.xlsx"));
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let relationship = |id: &str, kind: &str, target: &str| {
        format!(r#"<Relationship Id="{id}" Type="{REL_BASE}/{kind}" Target="{target}"/>"#)
    };
    let mut workbook_rels = String::new();
    if layout.quirks.decoy_styles {
        workbook_rels += r#"<Relationship Id="rId9" Type="http://schemas.microsoft.com/office/2007/relationships/stylesWithEffects" Target="decoy.xml"/>"#;
    }
    workbook_rels += &relationship("rId1", "worksheet", "/xl/worksheets/sheet1.xml");
    if layout.quirks.chart_sheet {
        workbook_rels += &relationship("rId4", "chartsheet", "/xl/chartsheets/sheet1.xml");
    }
    if let Some(target) = layout.styles_target {
        workbook_rels += &relationship("rId3", "styles", target);
    }
    if layout.quirks.later_styles {
        workbook_rels += &relationship("rId8", "styles", "decoy.xml");
    }
    if let Some(target) = layout.strings_target {
        workbook_rels += &relationship("rId2", "sharedStrings", target);
    }
    let rels_part = match layout.workbook.rsplit_once('/') {
        Some((dir, file)) => format!("{dir}/_rels/{file}.rels"),
        None => format!("_rels/{}.rels", layout.workbook),
    };
    let package_rels = format!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{OFFICE_DOCUMENT}" Target="{}"/></Relationships>"#,
        layout.office
    );
    let workbook_rels = format!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{workbook_rels}</Relationships>"#
    );
    let far = if far_cell {
        r#"<row r="400000"><c r="XFD400000"><v>7</v></c></row>"#
    } else {
        ""
    };
    let serial = if layout.quirks.fractional_time {
        "45292.04166666666"
    } else {
        "45306"
    };
    let sheet = format!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>when</t></is></c><c r="B1" t="inlineStr"><is><t>name</t></is></c></row><row r="2"><c r="A2" s="1"><v>{serial}</v></c><c r="B2" t="s"><v>0</v></c></row>{far}</sheetData></worksheet>"#
    );
    let mut workbook = WORKBOOK_WITH_ONE_SHEET.replace("Sales", "S");
    if layout.quirks.chart_sheet {
        workbook = workbook.replace(
            "</sheets>",
            r#"<sheet name="C" sheetId="2" r:id="rId4"/></sheets>"#,
        );
    }
    if layout.quirks.date1904 {
        workbook = workbook.replace("<sheets>", r#"<workbookPr date1904="1"/><sheets>"#);
    }
    let decoy = r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><cellXfs count="2"><xf numFmtId="0"/><xf numFmtId="0"/></cellXfs></styleSheet>"#;
    let strings = r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="1" uniqueCount="1"><si><t>val</t></si></sst>"#;
    let styles = r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><cellXfs count="2"><xf numFmtId="0"/><xf numFmtId="14" applyNumberFormat="1"/></cellXfs></styleSheet>"#;
    let mut parts = vec![
        ("_rels/.rels", package_rels.as_str()),
        (layout.workbook, workbook.as_str()),
        (rels_part.as_str(), workbook_rels.as_str()),
        ("xl/worksheets/sheet1.xml", sheet.as_str()),
        (layout.strings, strings),
        (layout.styles, styles),
    ];
    if layout.quirks.decoy_styles || layout.quirks.later_styles {
        parts.push(("xl/decoy.xml", decoy));
    }
    for (entry, body) in parts {
        zip.start_file(entry, opts).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    path
}

pub(super) const DATED_ROW: &str = "when,name\n2024-01-15,val\n";

pub(super) fn assert_follows(name: &str, layout: Layout) {
    let dir = tempfile::tempdir().unwrap();
    let book = write_layout(dir.path(), name, &layout, false);
    assert_eq!(
        convert_to_csv_result(&book).unwrap().replace("\r\n", "\n"),
        DATED_ROW,
        "{name}"
    );
    assert_eq!(sheet_names(&book).unwrap(), ["S"], "{name}");
}
