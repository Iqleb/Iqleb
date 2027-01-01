use crate::common::options::options_for;
use std::io::Write;
use std::path::Path;
use std::process::Command;

use iqleb_core::{convert, inspect, OutputFormat};

const CHILD_PATH: &str = "IQLEB_XLSX_OPEN_MEMORY_CHILD";
const CHILD_TEST: &str = "xlsx_open_memory::conversion_child";
const RELATIONSHIPS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PACKAGE: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";

#[test]
fn conversion_child() {
    let Some(input) = std::env::var_os(CHILD_PATH) else {
        return;
    };
    let input = Path::new(&input);
    let options = options_for(OutputFormat::Csv);
    let converted = convert(input, &input.with_extension("csv"), &options, |_| {});
    let inspected = inspect(input, None);
    println!("converted: {}", outcome(converted));
    println!("inspected: {}", outcome(inspected));
}

fn outcome<T>(result: Result<T, iqleb_core::IqlebError>) -> String {
    result.map_or_else(|error| error.to_string(), |_| "yes".to_owned())
}

fn convert_family(relationships: &str, sheets: &str, styles: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("family.xlsx");
    write_family(&input, relationships, sheets, styles);
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", CHILD_TEST, "--nocapture"])
        .env(CHILD_PATH, &input)
        .env("IQLEB_MEMORY_BUDGET_MB", "128")
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(output.status.success(), "{log}");
    log
}

fn write_family(path: &Path, relationships: &str, sheets: &str, styles: &str) {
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
                r#"<workbook xmlns="{MAIN}" xmlns:r="{RELATIONSHIPS}"><sheet name="S" sheetId="1" r:id="rId1"/>{sheets}</workbook>"#
            ),
        ),
        (
            "xl/_rels/workbook.xml.rels",
            format!(
                r#"<Relationships xmlns="{PACKAGE}"><Relationship Id="rId1" Type="{RELATIONSHIPS}/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="{RELATIONSHIPS}/styles" Target="styles.xml"/>{relationships}</Relationships>"#
            ),
        ),
        (
            "xl/worksheets/sheet1.xml",
            format!(
                r#"<worksheet xmlns="{MAIN}"><sheetData><row r="1"><c r="A1"><v>1</v></c></row><row r="2"><c r="A2"><v>2</v></c></row></sheetData></worksheet>"#
            ),
        ),
        ("xl/styles.xml", styles.to_owned()),
    ] {
        package
            .start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        package.write_all(body.as_bytes()).unwrap();
    }
    package.finish().unwrap();
}

fn assert_only_the_larger_is_refused(family: impl Fn(usize) -> String) {
    let small = family(1_000);
    assert!(small.contains("converted: yes"), "{small}");
    assert!(small.contains("inspected: yes"), "{small}");
    let large = family(8_000);
    let refusals = large.matches("workbook requires").count();
    assert_eq!(refusals, 2, "{large}");
}

#[test]
fn a_seeded_family_of_one_kind_is_charged() {
    let seed = "x".repeat(40_000);
    assert_only_the_larger_is_refused(|n| {
        let uses = r#"<xf numFmtId="0" fontId="0"/>"#.repeat(n);
        let styles = format!(
            r#"<styleSheet xmlns="{MAIN}"><fonts><font><name val="{seed}"/></font></fonts><cellXfs>{uses}</cellXfs></styleSheet>"#
        );
        convert_family("", "", &styles)
    });
}

#[test]
fn a_seeded_family_of_a_second_kind_is_charged() {
    let seed = "0".repeat(40_000);
    assert_only_the_larger_is_refused(|n| {
        let uses = r#"<xf numFmtId="200"/>"#.repeat(n);
        let styles = format!(
            r#"<styleSheet xmlns="{MAIN}"><numFmts><numFmt numFmtId="200" formatCode="{seed}"/></numFmts><cellXfs>{uses}</cellXfs></styleSheet>"#
        );
        convert_family("", "", &styles)
    });
}

#[test]
fn a_seeded_family_of_a_third_kind_is_charged() {
    let seed = "x".repeat(40_000);
    assert_only_the_larger_is_refused(|n| {
        let uses: String = (0..n)
            .map(|index| format!(r#"<sheet name="T{index}" sheetId="2" r:id="rId3"/>"#))
            .collect();
        let relationship = format!(
            r#"<Relationship Id="rId3" Type="{RELATIONSHIPS}/worksheet" Target="{seed}"/>"#
        );
        convert_family(&relationship, &uses, "<styleSheet/>")
    });
}

#[test]
fn a_seeded_family_in_a_damaged_part_is_charged() {
    let seed = "x".repeat(40_000);
    assert_only_the_larger_is_refused(|n| {
        let uses = r#"<xf numFmtId="0" fontId="0"/>"#.repeat(n);
        let styles = format!(
            r#"<styleSheet xmlns="{MAIN}"><fonts><font><name val="{seed}"/></font></fonts><colors></color><cellXfs>{uses}</cellXfs></styleSheet>"#
        );
        convert_family("", "", &styles)
    });
}

#[test]
fn a_seeded_family_after_escaped_text_is_charged() {
    let seed = "x".repeat(40_000);
    assert_only_the_larger_is_refused(|n| {
        let uses = r#"<xf numFmtId="0" fontId="0"/>"#.repeat(n);
        let styles = format!(
            r#"x&amp;<styleSheet xmlns="{MAIN}"><fonts><font><name val="{seed}"/></font></fonts><cellXfs>{uses}</cellXfs></styleSheet>"#
        );
        convert_family("", "", &styles)
    });
}
