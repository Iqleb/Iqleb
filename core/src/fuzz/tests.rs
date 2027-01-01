use std::io::Write;

use zip::write::SimpleFileOptions;

use super::{excel_dimensions, infer_nested_json, read_sqlite, with_temp_file};

fn workbook(sheet_name: &str, sheet_xml: &str) -> Vec<u8> {
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let parts = [
        (
            "_rels/.rels",
            r#"<Relationships><Relationship Id="rId1" Target="xl/workbook.xml"/></Relationships>"#
                .to_string(),
        ),
        (
            "xl/workbook.xml",
            format!(
                r#"<workbook><sheets><sheet name="{sheet_name}" sheetId="1" r:id="rId1"/></sheets></workbook>"#
            ),
        ),
        (
            "xl/_rels/workbook.xml.rels",
            r#"<Relationships><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>"#
                .to_string(),
        ),
        ("xl/worksheets/sheet1.xml", sheet_xml.to_string()),
    ];
    for (name, body) in parts {
        zip.start_file(name, opts).expect("start zip entry");
        zip.write_all(body.as_bytes()).expect("write zip entry");
    }
    zip.finish().expect("finish zip").into_inner()
}

#[test]
fn excel_dimensions_checks_the_workbooks_actual_sheet_name() {
    let bytes = workbook(
        "Arbitrary fuzz sheet",
        r#"<worksheet><dimension ref="A1:XFD1048576"/><sheetData>
           <row r="1"><c r="A1" t="inlineStr"><is><t>id</t></is></c></row>
           </sheetData></worksheet>"#,
    );

    let err = excel_dimensions(&bytes).expect_err("the selected sheet declares a cell bomb");
    assert_eq!(err.kind(), "needs-memory");
}

#[test]
fn nested_json_infers_the_production_wrapper_array() {
    let bytes = br#"{
        "metadata": [{"ignored": true}],
        "data": [
            {"nested": {"left": 1}},
            {"nested": {"right": 2}}
        ]
    }"#;

    assert_eq!(infer_nested_json(bytes).expect("wrapped records"), 1);
}

#[test]
fn nested_json_rejects_non_object_records_like_production() {
    let bytes = br#"[{"nested": {"value": 1}}, 2]"#;

    let err = infer_nested_json(bytes).expect_err("record 2 is not an object");
    assert_eq!(err.kind(), "invalid-data");
}

#[test]
fn sqlite_read_drains_a_real_database() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("input.sqlite");
    let conn = rusqlite::Connection::open(&path).expect("create sqlite database");
    conn.execute_batch(
        r#"
        CREATE TABLE "odd""table" (
            "id" INTEGER,
            "odd""name" TEXT,
            "payload" BLOB
        );
        INSERT INTO "odd""table" VALUES (1, 'one', X'00FF');
        INSERT INTO "odd""table" VALUES (2, NULL, NULL);
        "#,
    )
    .expect("populate sqlite database");
    drop(conn);

    let bytes = std::fs::read(path).expect("read sqlite database");
    assert_eq!(read_sqlite(&bytes).expect("read sqlite fuzz bytes"), 2);
}

#[test]
fn fuzz_temp_files_remove_parser_sidecars() {
    let mut sidecar = None;
    with_temp_file(b"SQLite format 3\0", "sqlite", |path| {
        let path = std::path::PathBuf::from(format!("{}-wal", path.display()));
        std::fs::write(&path, b"sidecar").expect("write simulated SQLite sidecar");
        sidecar = Some(path);
        Ok(())
    })
    .expect("run temp-file harness");

    let sidecar = sidecar.expect("capture sidecar path");
    assert!(
        !sidecar.exists(),
        "temporary parser sidecar survived: {}",
        sidecar.display()
    );
}
