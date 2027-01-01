use super::*;

fn recorded_then_removed() -> (tempfile::TempDir, KnownOutputs, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("report.parquet");
    std::fs::write(&file, b"data").unwrap();
    let outputs = KnownOutputs::default();
    outputs.record(file.clone());
    std::fs::remove_file(&file).unwrap();
    (dir, outputs, file)
}

#[cfg(target_os = "linux")]
mod linux_reveal {
    use super::*;
    use crate::test_exec::{spawning, write_executable};

    pub(super) fn recorded_file() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.parquet");
        std::fs::write(&file, b"x").unwrap();
        (dir, file)
    }

    pub(super) const HELD_OPENER: &str = "i=0; while [ ! -e \"$(dirname \"$0\")/release\" ] && [ $i -lt 400 ]; do i=$((i+1)); sleep 0.05; done; touch \"$(dirname \"$0\")/finished\"";

    pub(super) fn stub_opener(dir: &Path, name: &str, body: &str) -> PathBuf {
        let stub = dir.join(name);
        write_executable(&stub, format!("#!/bin/sh\n{body}\n"));
        stub
    }

    #[test]
    fn a_successful_reveal_never_runs_the_opener() {
        let (_dir, file) = recorded_file();

        let result = reveal_or_open_folder(&file, |_| true, OsStr::new("false"));

        assert!(result.is_ok());
    }

    #[test]
    fn a_failed_reveal_falls_back_to_opening_the_parent_folder() {
        let (dir, file) = recorded_file();
        let stub = stub_opener(
            dir.path(),
            "xdg-open-ok",
            "[ -d \"$1\" ] && case \"$1\" in /*) exit 0;; esac; exit 3",
        );

        let result = spawning(|| reveal_or_open_folder(&file, |_| false, stub.as_os_str()));

        assert!(result.is_ok());
    }

    #[test]
    fn a_failed_reveal_and_an_opener_exit_3_report_no_file_manager() {
        let (dir, file) = recorded_file();
        let stub = stub_opener(dir.path(), "xdg-open-3", "exit 3");

        let error =
            spawning(|| reveal_or_open_folder(&file, |_| false, stub.as_os_str())).unwrap_err();

        assert_eq!(error.kind, "no-file-manager");
        assert!(error.fields.is_empty());
    }

    #[test]
    fn a_still_running_opener_counts_as_success_without_blocking_the_command() {
        let (dir, file) = recorded_file();
        let stub = stub_opener(dir.path(), "xdg-open-slow", HELD_OPENER);

        let result = spawning(|| reveal_or_open_folder(&file, |_| false, stub.as_os_str()));

        assert!(result.is_ok());
        assert!(!dir.path().join("finished").exists());
        std::fs::write(dir.path().join("release"), "").unwrap();
    }

    #[test]
    fn a_failed_reveal_and_a_missing_opener_report_no_file_manager() {
        let (_dir, file) = recorded_file();

        let error = spawning(|| {
            reveal_or_open_folder(&file, |_| false, OsStr::new("iqleb-no-such-opener"))
        })
        .unwrap_err();

        assert_eq!(error.kind, "no-file-manager");
    }

    #[test]
    fn a_failed_reveal_without_a_reachable_parent_reports_no_file_manager() {
        let error = reveal_or_open_folder(
            Path::new("/nonexistent/a.parquet"),
            |_| false,
            OsStr::new("true"),
        )
        .unwrap_err();

        assert_eq!(error.kind, "no-file-manager");
    }
}

#[cfg(target_os = "linux")]
mod linux_open {
    use super::linux_reveal::{recorded_file, stub_opener};
    use super::*;
    use crate::test_exec::spawning;

    #[test]
    fn an_opener_exit_3_reports_no_application() {
        let (dir, file) = recorded_file();
        let stub = stub_opener(dir.path(), "xdg-open-3", "exit 3");

        let error =
            spawning(|| open_with_default_application(&file, stub.as_os_str())).unwrap_err();

        assert_eq!(error.kind, "no-application");
        assert!(error.fields.is_empty());
    }

    #[test]
    fn a_still_running_opener_counts_as_success_without_blocking_the_command() {
        let (dir, file) = recorded_file();
        let stub = stub_opener(
            dir.path(),
            "xdg-open-slow",
            super::linux_reveal::HELD_OPENER,
        );

        let result = spawning(|| open_with_default_application(&file, stub.as_os_str()));

        assert!(result.is_ok());
        assert!(!dir.path().join("finished").exists());
        std::fs::write(dir.path().join("release"), "").unwrap();
    }

    #[test]
    fn a_missing_opener_reports_no_application() {
        let (_dir, file) = recorded_file();

        let error =
            spawning(|| open_with_default_application(&file, OsStr::new("iqleb-no-such-opener")))
                .unwrap_err();

        assert_eq!(error.kind, "no-application");
    }

    #[test]
    fn a_file_named_like_an_option_reaches_the_opener_as_an_absolute_path() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("-h");
        std::fs::write(&file, b"x").unwrap();
        let stub = stub_opener(
            dir.path(),
            "xdg-open-abs",
            "[ -f \"$1\" ] && case \"$1\" in /*) exit 0;; esac; exit 3",
        );

        let result = spawning(|| open_with_default_application(&file, stub.as_os_str()));

        assert!(result.is_ok());
    }
}

#[test]
fn a_missing_recorded_output_reports_output_missing_with_its_file_and_folder() {
    let (dir, outputs, file) = recorded_then_removed();

    let error = gate(&outputs, &file.display().to_string()).unwrap_err();

    assert_eq!(error.kind, "output-missing");
    assert_eq!(error.fields["file"], "report.parquet");
    assert_eq!(error.fields["folder"], dir.path().display().to_string());
    assert!(error.message.starts_with("report.parquet is no longer in "));
}

#[test]
fn a_path_never_recorded_stays_forbidden() {
    let (dir, outputs, _) = recorded_then_removed();

    let error = gate(
        &outputs,
        &dir.path().join("other.parquet").display().to_string(),
    )
    .unwrap_err();

    assert_eq!(error.kind, "forbidden");
    assert!(error.fields.is_empty());
}

fn recorded_source() -> (tempfile::TempDir, KnownInputs, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("orders.csv");
    std::fs::write(&file, b"a,b\n").unwrap();
    let inputs = KnownInputs::default();
    inputs.record(&file);
    (dir, inputs, file)
}

#[test]
fn a_recorded_source_reaches_the_action_with_its_path() {
    let (_dir, inputs, file) = recorded_source();
    let mut reached = None;

    let result = with_source(&inputs, &file.display().to_string(), |candidate| {
        reached = Some(candidate);
        Ok(())
    });

    assert!(result.is_ok());
    assert_eq!(reached, Some(file));
}

#[test]
fn no_way_to_add_a_source_lets_an_action_reach_a_file_of_another_type() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("setup.exe");
    std::fs::write(&file, b"a,b\n").unwrap();
    let path = file.display().to_string();
    let stored = serde_json::from_value(serde_json::json!({
        "id": "1", "name": "setup.exe", "inputs": [path], "inputCount": 1,
        "outputs": [], "outputCount": 0, "from": "csv", "to": "json",
        "status": "done", "startedAt": 1, "finishedAt": 2, "durationMs": 1
    }))
    .unwrap();
    let (inputs, outputs) = (KnownInputs::default(), KnownOutputs::default());

    assert!(crate::commands::inspect::inspect_recorded(
        &inputs,
        &file,
        None,
        &iqleb_core::CsvOptions::default()
    )
    .is_err());
    inputs.record_all(std::slice::from_ref(&path));
    crate::history::admit(vec![stored], &inputs, &outputs);

    let refused = with_source(&inputs, &path, |_| panic!("the action ran")).unwrap_err();
    assert_eq!(refused.kind, "forbidden");
    let refused = choosable(true, &outputs, &inputs, &path).unwrap_err();
    assert_eq!(refused.kind, "forbidden");
}

#[test]
fn a_source_never_opened_is_forbidden_and_the_action_never_runs() {
    let (dir, inputs, _) = recorded_source();
    let other = dir.path().join("other.csv");
    std::fs::write(&other, b"a,b\n").unwrap();

    for path in [other.as_path(), dir.path()] {
        let error = with_source(&inputs, &path.display().to_string(), |_| {
            panic!("the action ran for {}", path.display())
        })
        .unwrap_err();

        assert_eq!(error.kind, "forbidden");
        assert!(error.fields.is_empty());
    }
}

#[test]
fn a_deleted_source_reports_source_missing_with_its_file_and_folder() {
    let (dir, inputs, file) = recorded_source();
    std::fs::remove_file(&file).unwrap();

    let error = with_source(&inputs, &file.display().to_string(), |_| {
        panic!("the action ran for a missing file")
    })
    .unwrap_err();

    assert_eq!(error.kind, "source-missing");
    assert_eq!(error.fields["file"], "orders.csv");
    assert_eq!(error.fields["folder"], dir.path().display().to_string());
    assert!(error.message.starts_with("orders.csv is no longer in "));
}

#[test]
fn a_source_that_goes_missing_while_it_opens_reports_source_missing() {
    let (_dir, inputs, file) = recorded_source();

    let error = with_source(&inputs, &file.display().to_string(), |candidate| {
        Err(missing_output(&candidate))
    })
    .unwrap_err();

    assert_eq!(error.kind, "source-missing");
    assert_eq!(error.fields["file"], "orders.csv");
}

#[test]
fn a_refused_mac_launch_of_a_file_that_is_there_means_no_app_opens_it() {
    let (_dir, _inputs, file) = recorded_source();

    let refused = opener_refused(true, &file, "Launcher failed");
    assert_eq!(refused.kind, "no-application");

    let elsewhere = opener_refused(false, &file, "Launcher failed");
    assert_eq!(elsewhere.kind, "open-failed");
    assert_eq!(elsewhere.fields["detail"], "Launcher failed");

    let gone = opener_refused(true, &file.with_extension("gone"), "Launcher failed");
    assert_eq!(gone.kind, "open-failed");
}

#[test]
fn another_failure_while_a_source_opens_keeps_its_kind() {
    let (_dir, inputs, file) = recorded_source();

    let error = with_source(&inputs, &file.display().to_string(), |_| {
        Err(AppError::new(AppErrorKind::NoApplication, "none", []))
    })
    .unwrap_err();

    assert_eq!(error.kind, "no-application");
}
