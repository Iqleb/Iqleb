use crate::common::error_fields::tag_text as tag;
use crate::common::packages::{central_header, wrong_crc};
use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat, SheetSelector};
use std::io::{Cursor, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;

const TYPES: &str = r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>"#;
const ROOT_RELS: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#;
const WORKBOOK: &str = r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="A" sheetId="1" r:id="rId1"/><sheet name="B" sheetId="2" r:id="rId2"/></sheets></workbook>"#;
const STYLES: &str = r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><cellXfs count="2"><xf numFmtId="0"/><xf numFmtId="14"/></cellXfs></styleSheet>"#;
const STRINGS: &str = r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="4" uniqueCount="4"><si><t>when</t></si><si><t>from A</t></si><si><t>from B</t></si><si><t>day</t></si></sst>"#;
const THEME: &str =
    r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Office"/>"#;
const APP: &str = r#"<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties"/>"#;

const RELATION: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn rels(styles: bool, strings: bool) -> String {
    let sheet = |id: u8| {
        format!(
            r#"<Relationship Id="rId{id}" Type="{RELATION}/worksheet" Target="worksheets/sheet{id}.xml"/>"#
        )
    };
    let styles = if styles {
        format!(r#"<Relationship Id="rId3" Type="{RELATION}/styles" Target="styles.xml"/>"#)
    } else {
        String::new()
    };
    let strings = if strings {
        format!(
            r#"<Relationship Id="rId4" Type="{RELATION}/sharedStrings" Target="sharedStrings.xml"/>"#
        )
    } else {
        String::new()
    };
    format!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{}{}{styles}{strings}<Relationship Id="rId5" Type="{RELATION}/theme" Target="theme/theme1.xml"/></Relationships>"#,
        sheet(1),
        sheet(2)
    )
}

fn sheet(text: u8, date: u32) -> String {
    format!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>3</v></c></row><row r="2"><c r="A2" t="s"><v>{text}</v></c><c r="B2" s="1"><v>{date}</v></c></row></sheetData></worksheet>"#
    )
}

struct Package {
    styles: bool,
    strings: bool,
}

impl Package {
    fn complete() -> Self {
        Self {
            styles: true,
            strings: true,
        }
    }

    fn bytes(&self) -> Vec<u8> {
        let rels = rels(self.styles, self.strings);
        let sheet_a = sheet(1, 45292);
        let sheet_b = sheet(2, 45293);
        let mut parts = vec![
            ("[Content_Types].xml", TYPES),
            ("_rels/.rels", ROOT_RELS),
            ("docProps/app.xml", APP),
            ("xl/workbook.xml", WORKBOOK),
            ("xl/_rels/workbook.xml.rels", rels.as_str()),
            ("xl/worksheets/sheet1.xml", sheet_a.as_str()),
            ("xl/worksheets/sheet2.xml", sheet_b.as_str()),
            ("xl/theme/theme1.xml", THEME),
        ];
        if self.styles {
            parts.push(("xl/styles.xml", STYLES));
        }
        if self.strings {
            parts.push(("xl/sharedStrings.xml", STRINGS));
        }
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, body) in parts {
            zip.start_file(name, options).unwrap();
            zip.write_all(body.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }
}

fn find(bytes: &[u8], needle: &[u8]) -> usize {
    bytes
        .windows(needle.len())
        .position(|window| window == needle)
        .unwrap_or_else(|| panic!("{} is not in the package", String::from_utf8_lossy(needle)))
}

fn local_header(bytes: &[u8], member: &str) -> usize {
    let central = central_header(bytes, member);
    u32::from_le_bytes(bytes[central + 42..central + 46].try_into().unwrap()) as usize
}

fn central_name_damaged(mut bytes: Vec<u8>, member: &str) -> Vec<u8> {
    let central = central_header(&bytes, member);
    bytes[central + 46] = b'y';
    bytes
}

fn without_member(bytes: &[u8], member: &str) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for index in 0..archive.len() {
        let file = archive.by_index_raw(index).unwrap();
        if file.name().is_ok_and(|name| name != member) {
            zip.raw_copy_file(file).unwrap();
        }
    }
    zip.finish().unwrap().into_inner()
}

fn run(bytes: &[u8], sheet: Option<&str>) -> Result<String, IqlebError> {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("book.xlsx");
    std::fs::write(&input, bytes).unwrap();
    let output = dir.path().join("book.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        sheet: sheet.map(|name| SheetSelector::Name(name.to_owned())),
        ..Default::default()
    };
    convert(&input, &output, &options, |_| {})?;
    Ok(std::fs::read_to_string(Path::new(&output)).unwrap())
}

fn assert_refused_as_damaged(bytes: &[u8], what: &str) {
    for sheet in [None, Some("A"), Some("B")] {
        let error = run(bytes, sheet).expect_err(&format!("{what} must be refused ({sheet:?})"));
        assert_eq!(error.kind(), "invalid-data", "{what} {sheet:?}: {error}");
        assert_eq!(
            tag(&error),
            "excel-undecodable",
            "{what} {sheet:?}: {error}"
        );
        assert!(
            error.to_string().ends_with("it is probably damaged"),
            "{what} {sheet:?}: {error}"
        );
    }
}

#[test]
fn an_intact_package_converts_each_sheet_with_its_own_cells_and_dates() {
    let bytes = Package::complete().bytes();
    assert_eq!(
        run(&bytes, Some("A")).unwrap(),
        "when,day\nfrom A,2024-01-01\n"
    );
    assert_eq!(
        run(&bytes, Some("B")).unwrap(),
        "when,day\nfrom B,2024-01-02\n"
    );
    assert_eq!(run(&bytes, None).unwrap(), "when,day\nfrom A,2024-01-01\n");
}

#[test]
fn a_changed_relationship_target_in_the_workbook_rels_is_refused() {
    let mut bytes = Package::complete().bytes();
    let at = find(&bytes, b"worksheets/sheet1.xml\"");
    bytes[at + 16] = b'2';
    assert_refused_as_damaged(&bytes, "a rels target changed under its checksum");
}

#[test]
fn a_wrong_checksum_on_any_member_the_reader_opens_is_refused() {
    for member in [
        "_rels/.rels",
        "xl/workbook.xml",
        "xl/_rels/workbook.xml.rels",
        "xl/worksheets/sheet1.xml",
        "xl/worksheets/sheet2.xml",
        "xl/styles.xml",
        "xl/sharedStrings.xml",
    ] {
        let bytes = wrong_crc(&Package::complete().bytes(), member);
        for sheet in [None, Some("A"), Some("B")] {
            if member.ends_with("sheet2.xml") && sheet != Some("B") {
                continue;
            }
            if member.ends_with("sheet1.xml") && sheet == Some("B") {
                continue;
            }
            let error = run(&bytes, sheet)
                .expect_err(&format!("a wrong checksum on {member} must be refused"));
            assert_eq!(error.kind(), "invalid-data", "{member} {sheet:?}: {error}");
            assert_eq!(
                tag(&error),
                "excel-undecodable",
                "{member} {sheet:?}: {error}"
            );
        }
    }
}

#[test]
fn a_damaged_central_directory_name_of_the_styles_part_is_refused() {
    let bytes = central_name_damaged(Package::complete().bytes(), "xl/styles.xml");
    assert_refused_as_damaged(&bytes, "a styles part with a damaged central name");
}

#[test]
fn a_styles_relationship_whose_part_is_missing_is_refused() {
    let bytes = without_member(&Package::complete().bytes(), "xl/styles.xml");
    assert_refused_as_damaged(&bytes, "a styles relationship with no part");
}

#[test]
fn a_package_with_no_styles_relationship_and_no_styles_part_converts_as_before() {
    let package = Package {
        styles: false,
        strings: true,
    };
    assert_eq!(
        run(&package.bytes(), Some("A")).unwrap(),
        "when,day\nfrom A,45292\n"
    );
}

#[test]
fn a_damaged_central_directory_name_of_a_part_the_reader_needs_is_refused() {
    for member in [
        "xl/workbook.xml",
        "xl/_rels/workbook.xml.rels",
        "xl/sharedStrings.xml",
        "xl/worksheets/sheet1.xml",
    ] {
        let bytes = central_name_damaged(Package::complete().bytes(), member);
        let error = run(&bytes, Some("A")).expect_err(&format!(
            "a damaged central name for {member} must be refused"
        ));
        assert_eq!(error.kind(), "invalid-data", "{member}: {error}");
        assert_eq!(tag(&error), "excel-undecodable", "{member}: {error}");
    }
}

#[test]
fn a_shared_strings_relationship_whose_part_is_missing_is_refused() {
    let bytes = without_member(&Package::complete().bytes(), "xl/sharedStrings.xml");
    let error = run(&bytes, Some("A")).expect_err("a sharedStrings relationship with no part");
    assert_eq!(error.kind(), "invalid-data", "{error}");
    assert_eq!(tag(&error), "excel-undecodable", "{error}");
}

#[test]
fn a_damaged_local_header_name_or_signature_is_refused() {
    let intact = Package::complete().bytes();
    let local = local_header(&intact, "xl/styles.xml");
    let mut name = intact.clone();
    name[local + 30] = b'y';
    let mut signature = intact.clone();
    signature[local] = b'Q';
    for (what, bytes) in [("name", name), ("signature", signature)] {
        let error = run(&bytes, Some("A")).expect_err(what);
        assert_eq!(error.kind(), "invalid-data", "{what}: {error}");
        assert_eq!(tag(&error), "excel-undecodable", "{what}: {error}");
    }
}

fn rich_package(sheets: usize) -> Vec<u8> {
    let sheet_tags: String = (1..=sheets)
        .map(|n| format!(r#"<sheet name="S{n}" sheetId="{n}" r:id="rId{n}"/>"#))
        .collect();
    let workbook = format!(
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="{RELATION}"><sheets>{sheet_tags}</sheets></workbook>"#
    );
    let relationships: String = (1..=sheets)
        .map(|n| {
            format!(
                r#"<Relationship Id="rId{n}" Type="{RELATION}/worksheet" Target="worksheets/sheet{n}.xml"/>"#
            )
        })
        .collect();
    let extra = sheets + 1;
    let workbook_rels = format!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{relationships}<Relationship Id="rId{extra}" Type="{RELATION}/styles" Target="styles.xml"/></Relationships>"#
    );
    let mut parts: Vec<(String, String)> = vec![
        ("[Content_Types].xml".into(), TYPES.into()),
        ("_rels/.rels".into(), ROOT_RELS.into()),
        ("xl/workbook.xml".into(), workbook),
        ("xl/_rels/workbook.xml.rels".into(), workbook_rels),
        ("xl/styles.xml".into(), STYLES.into()),
        ("xl/sharedStrings.xml".into(), STRINGS.into()),
    ];
    for n in 1..=sheets {
        parts.push((
            format!("xl/worksheets/sheet{n}.xml"),
            sheet(1, 45290 + n as u32),
        ));
        parts.push((
            format!("xl/worksheets/_rels/sheet{n}.xml.rels"),
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"/>"#.into(),
        ));
        parts.push((format!("xl/comments{n}.xml"), "<comments/>".into()));
        parts.push((format!("xl/drawings/drawing{n}.xml"), "<xdr/>".into()));
        parts.push((format!("xl/drawings/vmlDrawing{n}.vml"), "<xml/>".into()));
    }
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, body) in parts {
        zip.start_file(name, options).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn renamed(mut bytes: Vec<u8>, member: &str, to: &str, in_local: bool) -> Vec<u8> {
    assert_eq!(member.len(), to.len());
    let central = central_header(&bytes, member);
    bytes[central + 46..central + 46 + to.len()].copy_from_slice(to.as_bytes());
    if in_local {
        let local = u32::from_le_bytes(bytes[central + 42..central + 46].try_into().unwrap());
        let at = local as usize + 30;
        bytes[at..at + to.len()].copy_from_slice(to.as_bytes());
    }
    bytes
}

#[test]
fn a_central_name_that_becomes_another_members_name_is_refused() {
    for sheets in [2, 3, 4] {
        let intact = rich_package(sheets);
        let last = sheets;
        let before = sheets - 1;
        let pairs = [
            (
                format!("xl/worksheets/sheet{last}.xml"),
                format!("xl/worksheets/sheet{before}.xml"),
            ),
            (
                format!("xl/worksheets/sheet{before}.xml"),
                format!("xl/worksheets/sheet{last}.xml"),
            ),
            (
                format!("xl/worksheets/_rels/sheet{last}.xml.rels"),
                format!("xl/worksheets/_rels/sheet{before}.xml.rels"),
            ),
            (
                format!("xl/comments{last}.xml"),
                format!("xl/comments{before}.xml"),
            ),
            (
                format!("xl/drawings/drawing{last}.xml"),
                format!("xl/drawings/drawing{before}.xml"),
            ),
            (
                format!("xl/drawings/vmlDrawing{last}.vml"),
                format!("xl/drawings/vmlDrawing{before}.vml"),
            ),
        ];
        let dir = tempfile::tempdir().unwrap();
        for (victim, sibling) in pairs {
            for in_local in [false, true] {
                let bytes = renamed(intact.clone(), &victim, &sibling, in_local);
                let path = dir.path().join("book.xlsx");
                std::fs::write(&path, &bytes).unwrap();
                let what = format!("{sheets} sheets, {victim} -> {sibling}, local={in_local}");
                let converted = run(&bytes, None).expect_err(&what);
                assert_eq!(tag(&converted), "excel-undecodable", "{what}: {converted}");
                let inspected = iqleb_core::inspect(&path, None).expect_err(&what);
                assert_eq!(tag(&inspected), "excel-undecodable", "{what}: {inspected}");
            }
        }
        assert!(run(&intact, None).is_ok(), "{sheets} sheets, intact");
    }
}
