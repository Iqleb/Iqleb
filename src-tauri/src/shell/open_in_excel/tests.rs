use super::*;
use crate::commands::LaunchedResult;
use crate::known_outputs::{KnownOutputs, OutputLookup};
use crate::shell_common::RecordingNotifier;
use std::cell::RefCell;
use std::path::PathBuf;

const CLEAN: &str = r#"[{"a": 1}, {"a": 2}]"#;
const LOSSY: &str = r#"{"version": 3, "rows": [{"a": 1}]}"#;

fn written(dir: &Path, name: &str, contents: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, contents).unwrap();
    path
}

fn run(input: &Path) -> (Option<LaunchResult>, Vec<PathBuf>) {
    let calls = RefCell::new(Vec::new());
    let result = result_to_show(input, |output| {
        calls.borrow_mut().push(output.to_path_buf());
        Ok(())
    });
    (result, calls.into_inner())
}

#[test]
fn each_click_opens_a_new_workbook_and_keeps_the_earlier_ones() {
    let dir = tempfile::tempdir().unwrap();
    let input = written(dir.path(), "data.json", CLEAN);
    let mine = written(dir.path(), "data.xlsx", "mine");
    for name in ["data (1).xlsx", "data (2).xlsx"] {
        let (result, opened) = run(&input);
        assert!(result.is_none(), "{result:?}");
        assert_eq!(opened, [dir.path().join(name)]);
        assert!(opened[0].is_file());
    }
    assert_eq!(std::fs::read(mine).unwrap(), b"mine");
    assert_eq!(std::fs::read_to_string(input).unwrap(), CLEAN);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 4);
}

#[test]
fn data_left_out_keeps_the_workbook_closed_and_gives_the_window_the_reasons() {
    let dir = tempfile::tempdir().unwrap();
    let input = written(dir.path(), "data.json", LOSSY);
    let (result, opened) = run(&input);
    let result = result.unwrap();
    assert!(opened.is_empty());
    assert!(dir.path().join("data.xlsx").is_file());
    assert!(result.error.is_none());
    let notes = result.outcome.as_ref().unwrap().notes.join("\n");
    assert!(notes.contains("('version')"), "{notes}");
    assert!(leaves_data_out(result.outcome.as_ref().unwrap()));
}

#[test]
fn a_file_that_cannot_be_read_opens_nothing_and_leaves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let input = written(dir.path(), "data.parquet", "not parquet");
    let (result, opened) = run(&input);
    let result = result.unwrap();
    assert!(opened.is_empty());
    assert!(result.outcome.is_none());
    assert!(result.error.is_some());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn a_workbook_the_system_cannot_open_is_kept_and_can_be_opened_from_the_window() {
    let dir = tempfile::tempdir().unwrap();
    let input = written(dir.path(), "data.json", CLEAN);
    let result = result_to_show(&input, |_| Err("no app".to_owned())).unwrap();
    assert_eq!(result.error.as_ref().unwrap().kind, "open-failed");
    let output = result.outcome.as_ref().unwrap().output_path.clone();
    let known = KnownOutputs::default();
    LaunchedResult::new(Some(result)).take(&known);
    assert_eq!(known.lookup(&output), OutputLookup::Known);
}

#[test]
fn a_path_longer_than_excel_opens_is_not_handed_over() {
    for (units, refused) in [(EXCEL_PATH_UNITS, false), (EXCEL_PATH_UNITS + 1, true)] {
        let path = PathBuf::from("x".repeat(units));
        let tried = RefCell::new(false);
        let result = opened(&path, |_| {
            tried.replace(true);
            Ok(())
        });
        assert_eq!(tried.into_inner(), !refused);
        assert_eq!(
            result.err().map(|error| error.kind),
            refused.then(|| "workbook-path-too-long".to_owned())
        );
    }
}

#[test]
fn without_a_window_the_alert_names_the_workbook_and_every_reason() {
    for (contents, reason) in [(LOSSY, "('version')"), (CLEAN, "no app")] {
        let dir = tempfile::tempdir().unwrap();
        let input = written(dir.path(), "data.json", contents);
        let result = result_to_show(&input, |_| Err("no app".to_owned())).unwrap();
        let notifier = RecordingNotifier::new(true);
        alert(&result, &notifier);
        let alerts = notifier.alerts.borrow();
        let (title, body) = &alerts[0];
        assert_eq!(title, strings::APP_NAME);
        for text in ["data.xlsx", reason] {
            assert!(body.contains(text), "{text}: {body}");
        }
    }
}
