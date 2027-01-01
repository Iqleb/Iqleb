use super::assert_refused_without_touching_the_destination;
use crate::excel_support::{hand_built_sheet, write_workbook_with_extras};
use iqleb_core::{convert, inspect, ConvertOptions, OutputFormat, SheetSelector};
use std::path::{Path, PathBuf};

fn write_workbook_with_oversized_shared_strings(
    dir: &Path,
    name: &str,
    sheet_xml: &str,
) -> PathBuf {
    use std::io::Write;

    let path = write_workbook_with_extras(dir, name, sheet_xml, None, None, None);
    let file = std::fs::File::options()
        .read(true)
        .write(true)
        .open(&path)
        .unwrap();
    let mut zip = zip::ZipWriter::new_append(file).unwrap();
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("xl/sharedStrings.xml", opts).unwrap();
    zip.write_all(b"<sst xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><si><t>first</t></si><!--").unwrap();
    let chunk = [b' '; 8 * 1024];
    for _ in 0..=(128 * 1024 * 1024 / chunk.len()) {
        zip.write_all(&chunk).unwrap();
    }
    zip.write_all(b"--></sst>").unwrap();
    zip.finish().unwrap();
    path
}

#[test]
fn valid_shared_strings_resolve_and_absent_shared_strings_remain_a_valid_control() {
    let dir = tempfile::tempdir().unwrap();
    let sheet = hand_built_sheet(
        "",
        r#"<row r="1"><c r="A1" t="s"><v>0</v></c></row>
           <row r="2"><c r="A2" t="s"><v>1</v></c></row>"#,
    );
    let valid_shared = r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><si><t>title</t></si><si><t>content</t></si></sst>"#;
    let book = write_workbook_with_extras(
        dir.path(),
        "valid_shared",
        &sheet,
        None,
        Some(valid_shared),
        None,
    );
    let info = inspect(&book, None).unwrap();
    assert_eq!(info.columns[0].name, "title");
    assert_eq!(info.sample[0][0], Some("content".to_string()));

    let output = dir.path().join("valid_shared_out.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    convert(&book, &output, &options, |_| {}).unwrap();
    assert_eq!(
        std::fs::read_to_string(&output).unwrap(),
        "title\ncontent\n"
    );

    let inline_sheet = hand_built_sheet(
        "",
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>title</t></is></c></row>
           <row r="2"><c r="A2" t="inlineStr"><is><t>content</t></is></c></row>"#,
    );
    let absent_book =
        write_workbook_with_extras(dir.path(), "absent_shared", &inline_sheet, None, None, None);
    let absent_output = dir.path().join("absent_shared_out.csv");
    convert(&absent_book, &absent_output, &options, |_| {}).unwrap();
    assert_eq!(
        std::fs::read_to_string(&absent_output).unwrap(),
        "title\ncontent\n"
    );
}

#[test]
fn corrupt_shared_strings_xml_is_rejected_instead_of_silently_dropping_strings() {
    let sheet = hand_built_sheet(
        "",
        r#"<row r="1"><c r="A1" t="s"><v>0</v></c></row>
           <row r="2"><c r="A2" t="s"><v>1</v></c></row>"#,
    );
    for (name, strings) in [
        ("corrupt", "<si><t>broken"),
        ("truncated", "<si><t>first</t></si>"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let shared = format!(
            r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">{strings}"#
        );
        let book = write_workbook_with_extras(dir.path(), name, &sheet, None, Some(&shared), None);

        assert_refused_without_touching_the_destination(&book, "invalid-data");
    }
}

#[test]
fn over_limit_shared_strings_metadata_is_rejected_instead_of_silently_dropping_strings() {
    let dir = tempfile::tempdir().unwrap();
    let sheet = hand_built_sheet(
        "",
        r#"<row r="1"><c r="A1" t="s"><v>0</v></c></row>
           <row r="2"><c r="A2" t="s"><v>1</v></c></row>"#,
    );
    let book =
        write_workbook_with_oversized_shared_strings(dir.path(), "over_limit_shared", &sheet);

    let message = assert_refused_without_touching_the_destination(&book, "read-failed");
    assert!(message.contains("text table"), "{message}");
    assert!(message.contains("MiB"), "{message}");
}

fn write_workbook_with_large_shared_strings(dir: &Path, name: &str, strings: usize) -> PathBuf {
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

    let path = dir.join(format!("{name}.xlsx"));
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let last = strings - 1;
    let parts = [
        (
            "_rels/.rels",
            format!(
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}/officeDocument" Target="xl/workbook.xml"/></Relationships>"#
            ),
        ),
        (
            "xl/workbook.xml",
            format!(
                r#"<workbook xmlns="{MAIN}" xmlns:r="{REL}"><sheets><sheet name="Sales" sheetId="1" r:id="rId1"/><sheet name="Summary" sheetId="2" r:id="rId2"/></sheets></workbook>"#
            ),
        ),
        (
            "xl/_rels/workbook.xml.rels",
            format!(
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="{REL}/worksheet" Target="worksheets/sheet2.xml"/><Relationship Id="rId3" Type="{REL}/sharedStrings" Target="sharedStrings.xml"/></Relationships>"#
            ),
        ),
        (
            "xl/worksheets/sheet1.xml",
            hand_built_sheet(
                "",
                &format!(
                    r#"<row r="1"><c r="A1" t="s"><v>0</v></c></row><row r="2"><c r="A2" t="s"><v>{last}</v></c></row>"#
                ),
            ),
        ),
        (
            "xl/worksheets/sheet2.xml",
            hand_built_sheet(
                "",
                r#"<row r="1"><c r="A1"><v>1</v></c><c r="B1"><v>250</v></c></row><row r="2"><c r="A2"><v>2</v></c><c r="B2"><v>310</v></c></row>"#,
            ),
        ),
    ];
    for (entry, body) in parts {
        zip.start_file(entry, opts).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.start_file("xl/sharedStrings.xml", opts).unwrap();
    zip.write_all(
        format!(r#"<sst xmlns="{MAIN}" count="{strings}" uniqueCount="{strings}">"#).as_bytes(),
    )
    .unwrap();
    let mut buffer = Vec::with_capacity(1 << 20);
    for i in 0..strings {
        write!(
            buffer,
            "<si><t>Customer {i:07} Ltd, customer{i:07}@example.com</t></si>"
        )
        .unwrap();
        if buffer.len() >= 1 << 20 {
            zip.write_all(&buffer).unwrap();
            buffer.clear();
        }
    }
    zip.write_all(&buffer).unwrap();
    zip.write_all(b"</sst>").unwrap();
    zip.finish().unwrap();
    path
}

#[test]
fn a_compressible_shared_strings_table_over_64_mib_converts_every_sheet_and_inspects() {
    const STRINGS: usize = 1_100_000;
    let dir = tempfile::tempdir().unwrap();
    let book = write_workbook_with_large_shared_strings(dir.path(), "large_shared", STRINGS);
    let part_bytes = zip::ZipArchive::new(std::fs::File::open(&book).unwrap())
        .unwrap()
        .by_name("xl/sharedStrings.xml")
        .unwrap()
        .size();
    assert!(part_bytes > 64 * 1024 * 1024, "fixture must exceed 64 MiB");

    let info = inspect(&book, None).expect("a large table must inspect");
    assert_eq!(info.sheet_names, ["Sales", "Summary"]);

    let output = dir.path().join("sales.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    convert(&book, &output, &options, |_| {}).expect("a large table must convert");
    let last = STRINGS - 1;
    assert_eq!(
        std::fs::read_to_string(&output).unwrap(),
        format!(
            "\"Customer 0000000 Ltd, customer0000000@example.com\"
\"Customer {last:07} Ltd, customer{last:07}@example.com\"
"
        )
    );

    let summary = dir.path().join("summary.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        sheet: Some(SheetSelector::Name("Summary".into())),
        ..Default::default()
    };
    convert(&book, &summary, &options, |_| {}).expect("a sheet without text must convert");
    assert_eq!(
        std::fs::read_to_string(&summary).unwrap(),
        "1,250
2,310
"
    );
}
