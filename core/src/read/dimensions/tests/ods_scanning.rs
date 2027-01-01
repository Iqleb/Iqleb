use super::support::*;
use super::*;
use std::io::Write;

#[test]
fn ods_sheet_scanning_accepts_attribute_quotes_and_xml_whitespace() {
    for xml in [
        "<table:table table:name='Sales'><table:table-row table:number-rows-repeated='2'><table:table-cell office:value-type='float' table:number-columns-repeated='3'/></table:table-row></table:table>",
        "<table:table\n table:name=\"Sales\"><table:table-row table:number-rows-repeated=\"2\"><table:table-cell office:value-type=\"float\" table:number-columns-repeated=\"3\"/></table:table-row></table:table>",
    ] {
        assert_eq!(ods_sheets(xml.as_bytes()).unwrap(), [("Sales".into(), (2, 3))]);
    }
}

#[test]
fn ods_sheet_scanning_counts_values_formulas_and_covered_cells() {
    let row = "<table:table-cell office:value=\"1\"/><table:table-cell table:formula=\"of:=1\"/><table:covered-table-cell office:string-value=\"x\"/>";
    assert_eq!(ods_row_columns(row), 3);
}

#[test]
fn ods_sheet_scanning_rejects_unfinished_xml_and_invalid_repeat_counts() {
    for xml in [
        "<table:table table:name=\"Sales\"><table:table-row>",
        "<table:table table:name=\"Sales\"><table:table-row table:number-rows-repeated=\"many\"/></table:table>",
    ] {
        assert!(ods_sheets(xml.as_bytes()).is_err(), "accepted {xml}");
    }
}

pub(super) fn write_ods(path: &Path, prefix: &str, padding: usize, suffix: &str) {
    let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("content.xml", options).unwrap();
    zip.write_all(prefix.as_bytes()).unwrap();
    let block = [b' '; 8192];
    let mut remaining = padding;
    while remaining > 0 {
        let count = remaining.min(block.len());
        zip.write_all(&block[..count]).unwrap();
        remaining -= count;
    }
    zip.write_all(suffix.as_bytes()).unwrap();
    zip.finish().unwrap();
}

#[test]
fn ods_preflight_rejects_xml_variants_that_bypass_the_legacy_scan() {
    let dir = tempfile::tempdir().unwrap();
    let table = "<table:table table:name=\"sheet\"><table:table-row table:number-rows-repeated=\"1048576\"><table:table-cell office:value-type=\"float\" table:number-columns-repeated=\"16384\"/></table:table-row></table:table>";
    let variants = [
        ("double_quotes", "<root>", 0, table, "</root>"),
        (
            "single_quotes",
            "<root><table:table table:name='sheet'><table:table-row table:number-rows-repeated='1048576'><table:table-cell office:value-type='float' table:number-columns-repeated='16384'/></table:table-row></table:table></root>",
            0,
            "",
            "",
        ),
        (
            "newline",
            "<root><table:table\n table:name=\"sheet\"><table:table-row table:number-rows-repeated=\"1048576\"><table:table-cell office:value-type=\"float\" table:number-columns-repeated=\"16384\"/></table:table-row></table:table></root>",
            0,
            "",
            "",
        ),
        ("padded", "<root>", 64 * 1024 * 1024 + 1, table, "</root>"),
    ];

    for (name, prefix, padding, content, suffix) in variants {
        let path = dir.path().join(format!("{name}.ods"));
        write_ods(&path, prefix, padding, &format!("{content}{suffix}"));
        let error = check_ods_document(&path, 2 * 1024 * 1024 * 1024)
            .expect_err("an oversized ODS must be rejected before its reader opens it");
        assert_eq!(error.kind(), "needs-memory", "{name}: {error}");
    }
}

#[test]
fn ods_sheet_scanning_reads_repeat_counts_and_names_by_their_qualified_name() {
    let sheet = |table: &str, row: &str, cell: &str| {
        ods_sheets(format!(
            "<table:table {table}><table:table-row {row}><table:table-cell office:value-type=\"float\" {cell}/></table:table-row></table:table>"
        ).as_bytes())
    };
    assert_eq!(
        sheet(
            r#"table:name="A""#,
            r#"table:number-rows-repeated="4""#,
            r#"table:number-columns-repeated="5""#
        )
        .unwrap(),
        [("A".into(), (4, 5))]
    );
    assert_eq!(
        sheet(
            r#"name="B" table:name="A""#,
            r#"number-rows-repeated="2" table:number-rows-repeated="4""#,
            r#"number-columns-repeated="2" table:number-columns-repeated="5""#
        )
        .unwrap(),
        [("A".into(), (4, 5))]
    );
    assert_eq!(
        sheet(
            r#"table:name="A" name="B""#,
            r#"table:number-rows-repeated="4" number-rows-repeated="2""#,
            r#"table:number-columns-repeated="5" number-columns-repeated="2""#
        )
        .unwrap(),
        [("A".into(), (4, 5))]
    );
    assert_eq!(
        sheet(
            r#"table:name="A""#,
            r#"number-rows-repeated="4""#,
            r#"number-columns-repeated="5""#
        )
        .unwrap(),
        [("A".into(), (1, 1))]
    );
    assert!(sheet(r#"name="A""#, "", "").is_err());
}

#[test]
fn ods_sheet_scanning_counts_a_cell_only_for_the_qualified_value_attributes() {
    for (name, value) in [
        ("office:value", "1"),
        ("office:string-value", "x"),
        ("office:date-value", "2020-01-01"),
        ("office:time-value", "PT1H"),
        ("office:boolean-value", "true"),
        ("office:value-type", ""),
        ("table:formula", "of:=1"),
    ] {
        let columns = |attribute: &str| {
            ods_row_columns(&format!(
                r#"<table:table-cell table:number-columns-repeated="3" {attribute}="{value}"/>"#
            ))
        };
        assert_eq!(columns(name), 3, "{name}");
        assert_eq!(columns(name.split(':').nth(1).unwrap()), 1, "{name}");
    }
}

#[test]
fn ods_sheet_scanning_names_an_empty_table_by_its_qualified_name() {
    assert_eq!(
        ods_sheets(r#"<table:table table:name="A"/>"#.as_bytes()).unwrap(),
        [("A".into(), (0, 1))]
    );
    assert!(ods_sheets(r#"<table:table name="A"/>"#.as_bytes()).is_err());
}
