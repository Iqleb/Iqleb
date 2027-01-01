use super::*;
use crate::error::AppErrorKind;
use crate::known_outputs::OutputLookup;
use crate::publish::PUBLISHED_FIELD;

#[test]
fn a_result_is_handed_out_once_and_its_kept_workbook_may_be_opened() {
    let dir = tempfile::tempdir().unwrap();
    let kept = dir.path().join("data.xlsx");
    std::fs::write(&kept, b"x").unwrap();
    let kept = kept.display().to_string();
    let error = AppError::new(
        AppErrorKind::Internal,
        "the check failed",
        [(PUBLISHED_FIELD, kept.clone())],
    );
    let known = KnownOutputs::default();
    let launched = LaunchedResult::new(Some(LaunchResult {
        input: "data.json".to_owned(),
        outcome: None,
        error: Some(error),
    }));

    assert_eq!(known.lookup(&kept), OutputLookup::Unknown);
    assert_eq!(launched.take(&known).unwrap().input, "data.json");
    assert_eq!(known.lookup(&kept), OutputLookup::Known);
    assert!(launched.take(&known).is_none());
}
