use std::io::Write;
use std::path::{Path, PathBuf};

use zip::write::SimpleFileOptions;

use super::workbook::part_holds_values;
use super::{load, sheets, Budget};

const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const RELS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const BUDGET: u64 = 1 << 20;
const LIMIT: usize = 32;

fn nested(depth: usize) -> String {
    "<a>".repeat(depth) + &"</a>".repeat(depth)
}

fn package(dir: &Path, replaced: Option<(&str, String)>) -> PathBuf {
    let path = dir.join("scan.xlsx");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let parts = [
        (
            "[Content_Types].xml",
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>"#.to_owned(),
        ),
        (
            "_rels/.rels",
            format!(r#"<Relationships xmlns="{RELS}"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#),
        ),
        (
            "xl/workbook.xml",
            format!(r#"<workbook xmlns="{MAIN}" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sales" sheetId="1" r:id="rId1"/></sheets></workbook>"#),
        ),
        (
            "xl/_rels/workbook.xml.rels",
            format!(r#"<Relationships xmlns="{RELS}"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#),
        ),
        (
            "xl/sharedStrings.xml",
            format!(r#"<sst xmlns="{MAIN}"><si><t>x</t></si></sst>"#),
        ),
        (
            "xl/styles.xml",
            format!(r#"<styleSheet xmlns="{MAIN}"><cellXfs count="1"><xf numFmtId="0"/></cellXfs></styleSheet>"#),
        ),
        (
            "xl/worksheets/sheet1.xml",
            format!(r#"<worksheet xmlns="{MAIN}"><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData></worksheet>"#),
        ),
    ];
    for (name, text) in parts {
        let text = match &replaced {
            Some((target, replacement)) if *target == name => replacement.clone(),
            _ => text,
        };
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    path
}

fn deep(root: &str, depth: usize) -> String {
    format!("<{root} xmlns=\"{MAIN}\">{}</{root}>", nested(depth))
}

fn deep_workbook_relationships(depth: usize) -> String {
    format!(
        "<Relationships xmlns=\"{RELS}\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/>{}</Relationships>",
        nested(depth)
    )
}

fn deep_content_types(depth: usize) -> String {
    format!(
        "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">{}</Types>",
        nested(depth)
    )
}

fn deep_package_relationships(depth: usize) -> String {
    format!(
        "<Relationships xmlns=\"{RELS}\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/>{}</Relationships>",
        nested(depth)
    )
}

fn refused<T>(result: Result<T, crate::IqlebError>) -> String {
    match result {
        Ok(_) => panic!("expected a refusal"),
        Err(error) => error.to_string(),
    }
}

fn refusal(part: &str) -> String {
    format!(
        "{part}: XML element depth is {}, above the {LIMIT} limit",
        LIMIT + 1
    )
}

type Build = fn(usize) -> String;

fn calamine_path_parts() -> Vec<(&'static str, Build)> {
    vec![
        ("[Content_Types].xml", deep_content_types),
        ("_rels/.rels", deep_package_relationships),
        ("xl/workbook.xml", |depth| deep("workbook", depth)),
        ("xl/_rels/workbook.xml.rels", deep_workbook_relationships),
        ("xl/sharedStrings.xml", |depth| deep("sst", depth)),
        ("xl/styles.xml", |depth| deep("styleSheet", depth)),
    ]
}

#[test]
fn the_calamine_load_refuses_a_part_one_past_the_limit_before_parsing_it() {
    for (part, build) in calamine_path_parts() {
        let dir = tempfile::tempdir().unwrap();
        let path = package(dir.path(), Some((part, build(LIMIT))));
        let message = refused(load(&path, &Budget::new(&path, BUDGET)));
        assert!(message.contains(&refusal(part)), "{part}: {message}");
    }
}

#[test]
fn the_calamine_load_accepts_a_part_at_the_limit() {
    for (part, build) in calamine_path_parts() {
        let dir = tempfile::tempdir().unwrap();
        let path = package(dir.path(), Some((part, build(LIMIT - 1))));
        if let Err(error) = load(&path, &Budget::new(&path, BUDGET)) {
            assert!(
                !error.to_string().contains("XML element depth"),
                "{part}: {error}"
            );
        }
    }
}

#[test]
fn the_calamine_sheet_listing_refuses_a_part_one_past_the_limit() {
    for (part, build) in calamine_path_parts() {
        let dir = tempfile::tempdir().unwrap();
        let path = package(dir.path(), Some((part, build(LIMIT))));
        let message = sheets(&path).expect_err("refused").to_string();
        assert!(message.contains(&refusal(part)), "{part}: {message}");
    }
}

#[test]
fn a_started_value_element_holds_values() {
    let dir = tempfile::tempdir().unwrap();
    let path = package(dir.path(), None);
    assert_eq!(
        part_holds_values(&path, "Sales", &mut { BUDGET }),
        Some(true)
    );
}

#[test]
fn a_sheet_without_value_elements_holds_none() {
    let dir = tempfile::tempdir().unwrap();
    let empty =
        format!(r#"<worksheet xmlns="{MAIN}"><sheetData><row><c/></row></sheetData></worksheet>"#);
    let path = package(dir.path(), Some(("xl/worksheets/sheet1.xml", empty)));
    assert_eq!(
        part_holds_values(&path, "Sales", &mut { BUDGET }),
        Some(false)
    );
}

#[test]
fn a_workbook_part_one_past_the_depth_limit_is_left_to_the_reader() {
    let dir = tempfile::tempdir().unwrap();
    let path = package(
        dir.path(),
        Some(("xl/workbook.xml", deep("workbook", LIMIT))),
    );
    assert_eq!(part_holds_values(&path, "Sales", &mut { BUDGET }), None);
}

#[test]
fn a_worksheet_body_past_the_depth_limit_is_not_scanned_ahead_of_the_reader() {
    let dir = tempfile::tempdir().unwrap();
    let path = package(
        dir.path(),
        Some(("xl/worksheets/sheet1.xml", deep("worksheet", LIMIT))),
    );
    assert_eq!(
        part_holds_values(&path, "Sales", &mut { BUDGET }),
        Some(false)
    );
}

#[test]
fn the_styles_parser_refuses_depth_past_the_limit_by_itself() {
    let at_limit = deep("styleSheet", LIMIT - 1);
    assert!(super::styles::parse_styles_xml(at_limit.as_bytes()).is_ok());
    let message = super::styles::parse_styles_xml(deep("styleSheet", LIMIT).as_bytes())
        .expect_err("refused")
        .to_string();
    assert!(message.contains(&refusal("xl/styles.xml")), "{message}");
}

#[test]
fn the_shared_strings_index_refuses_depth_past_the_limit_by_itself() {
    let build = |depth: usize| {
        let mut temp = tempfile::tempfile().unwrap();
        write!(temp, "<sst><si><t>x</t></si>{}</sst>", nested(depth)).unwrap();
        super::shared_strings::from_temp_file(temp)
    };
    assert!(build(LIMIT - 1).is_ok());
    let message = refused(build(LIMIT));
    assert!(
        message.contains(&refusal("xl/sharedStrings.xml")),
        "{message}"
    );
}
