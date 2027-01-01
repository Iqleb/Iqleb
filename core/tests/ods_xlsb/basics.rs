use super::support::*;
use crate::common;
use common::{convert_to, schema_of};
use iqleb_core::{inspect, InputFormat, IqlebError, OutputFormat, SheetSelector};

#[test]
fn ods_reads_its_sheet_row_count_and_types() {
    let dir = tempfile::tempdir().unwrap();
    let ods = stage_fixture(dir.path(), "people.ods");

    let info = inspect(&ods, None).unwrap();
    assert_eq!(info.format, InputFormat::Ods);
    assert_eq!(info.sheet_names, vec!["people"]);
    assert_eq!(info.row_count, Some(3));
    assert_eq!(
        schema_of(&info),
        vec![
            ("id".to_string(), "integer".to_string()),
            ("score".to_string(), "float".to_string()),
            ("name".to_string(), "string".to_string()),
            ("joined".to_string(), "date".to_string()),
        ]
    );
    assert_eq!(info.sample[0][2], Some("Amina".to_string()));
}

#[test]
fn ods_converts_to_parquet_preserving_schema_and_rows() {
    let dir = tempfile::tempdir().unwrap();
    let ods = stage_fixture(dir.path(), "people.ods");
    let before = inspect(&ods, None).unwrap();

    let parquet = convert_to(&ods, OutputFormat::Parquet);
    let after = inspect(&parquet, None).unwrap();

    assert_eq!(after.row_count, Some(3));
    assert_eq!(schema_of(&after), schema_of(&before));
    assert_eq!(after.sample, before.sample);
}

#[test]
fn ods_honours_the_sheet_selector() {
    let dir = tempfile::tempdir().unwrap();
    let ods = stage_fixture(dir.path(), "people.ods");

    let by_index = inspect(&ods, Some(&SheetSelector::Index(0))).unwrap();
    assert_eq!(by_index.columns[0].name, "id");

    let by_name = inspect(&ods, Some(&SheetSelector::Name("people".into()))).unwrap();
    assert_eq!(by_name.row_count, Some(3));

    let missing = inspect(&ods, Some(&SheetSelector::Name("nope".into()))).unwrap_err();
    match &missing {
        IqlebError::SheetNotFound { available, .. } => assert!(available.contains("people")),
        other => panic!("expected SheetNotFound, got {other}"),
    }
}
