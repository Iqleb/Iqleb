use super::support::*;
use super::*;

fn write_minimal_xlsx(dir: &Path, sheet_xml: &str) -> PathBuf {
    write_xlsx_with(dir, sheet_xml, &[])
}

#[test]
fn sheets_resolve_without_calamine() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_minimal_xlsx(
        dir.path(),
        &sheet(r#"<row r="1"><c r="A1" t="inlineStr"><is><t>id</t></is></c></row>"#),
    );
    match sheets(&path) {
        Some(Ok(found)) => assert_eq!(
            found,
            [Sheet {
                name: "Sales".into(),
                kind: SheetKind::Worksheet,
                hidden: false
            }]
        ),
        Some(Err(e)) => panic!("expected sheets, got an error: {e}"),
        None => panic!("expected sheets, got a fallback signal"),
    }
}

#[test]
fn sheets_fall_back_when_workbook_xml_is_unresolvable() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("not-really.xlsx");
    let file = File::create(&path).unwrap();
    zip::ZipWriter::new(file).finish().unwrap();

    assert!(sheets(&path).is_none());
    assert!(open(&path, None, &ConversionCancellation::new()).is_none());
}

#[test]
fn open_reads_a_small_sheet_end_to_end() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_minimal_xlsx(
        dir.path(),
        &sheet(
            r#"<row r="1"><c r="A1" t="inlineStr"><is><t>id</t></is></c></row>
               <row r="2"><c r="A2"><v>7</v></c></row>
               <row r="3"><c r="A3"><v>9</v></c></row>"#,
        ),
    );
    let Some(Ok(source)) = open(&path, None, &ConversionCancellation::new()) else {
        panic!("expected a resolved BatchSource");
    };
    assert_eq!(source.total_rows, Some(2));
    let rows: Vec<RecordBatch> = source.batches.map(|b| b.unwrap()).collect();
    let total: usize = rows.iter().map(|b| b.num_rows()).sum();
    assert_eq!(total, 2);
}

#[test]
fn a_sparse_sheet_spanning_more_cells_than_the_ceiling_is_refused_before_any_row() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_minimal_xlsx(
        dir.path(),
        &sheet(
            r#"<row r="1"><c r="A1" t="inlineStr"><is><t>h</t></is></c></row>
               <row r="1048576"><c r="XFD1048576"><v>1</v></c></row>"#,
        ),
    );
    let Some(Err(err)) = open(&path, None, &ConversionCancellation::new()) else {
        panic!("expected the sparse sheet to be refused");
    };
    assert_eq!(err.kind(), "needs-memory");
    let message = err.to_string();
    assert!(
        message.contains("a sheet 'Sales' that spans 17,179,869,184 cells, above the limit of 1,073,741,824 cells"),
        "{message}"
    );
}

#[test]
fn open_reports_empty_input_for_a_truly_empty_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_minimal_xlsx(dir.path(), &sheet(""));
    let Some(Err(err)) = open(&path, None, &ConversionCancellation::new()) else {
        panic!("expected a real error for an empty sheet");
    };
    assert_eq!(err.kind(), "empty-input");
}

#[test]
fn a_header_only_sheet_is_a_valid_read_with_zero_data_rows() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_minimal_xlsx(
        dir.path(),
        &sheet(r#"<row r="1"><c r="A1" t="inlineStr"><is><t>id</t></is></c></row>"#),
    );
    let Some(Ok(source)) = open(&path, None, &ConversionCancellation::new()) else {
        panic!("expected a resolved BatchSource");
    };
    assert_eq!(source.total_rows, Some(0));
}

#[test]
fn a_walked_sheet_whose_xml_is_ill_formed_is_refused_in_our_words_under_the_workbook_path() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_minimal_xlsx(dir.path(), "<worksheet><sheetData></worksheet>");
    let error = walk_part(
        &path,
        "xl/worksheets/sheet1.xml",
        &[],
        &SharedStrings::empty(),
        false,
        RowBound::UNBOUNDED,
        u64::MAX,
        |_| Ok(()),
    )
    .map(drop)
    .unwrap_err();
    let IqlebError::InvalidData {
        path: shown,
        detail,
        ..
    } = &error
    else {
        panic!("{error}");
    };
    assert_eq!(shown, &path.display().to_string());
    assert_eq!(detail.tag(), Some("excel-undecodable"));
}
