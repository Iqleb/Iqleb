use super::sweep_tests::age;
use super::*;
use crate::test_exec::LockedSpawn;

#[test]
#[cfg(windows)]
fn unicode_case_expansion_does_not_lengthen_reservation_names() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(format!("{}.csv", "ß".repeat(120)));
    std::fs::write(&input, "value\n777\n").unwrap();
    let output = unique_output_path(&input, OutputFormat::Parquet).unwrap();
    iqleb_core::convert(&input, output.path(), &Default::default(), |_| {}).unwrap();
    assert!(output.path().is_file());
}

#[test]
fn a_legal_250_byte_output_name_is_reserved_and_converts() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(format!("{}.csv", "y".repeat(242)));
    std::fs::write(&input, "value\n777\n").unwrap();
    let output = unique_output_path(&input, OutputFormat::Parquet).unwrap();
    assert_eq!(output.path(), input.with_extension("parquet"));
    iqleb_core::convert(&input, output.path(), &Default::default(), |_| {}).unwrap();
    assert!(output.path().is_file());
    drop(output);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[test]
fn batch_planning_reserves_every_name_before_any_output_exists() {
    let dir = tempfile::tempdir().unwrap();
    let planned = plan_file_outputs(
        vec![dir.path().join("data.csv"), dir.path().join("data.json")],
        OutputFormat::Parquet,
    )
    .unwrap();
    assert_eq!(
        planned[0].1.as_ref().unwrap().path(),
        dir.path().join("data.parquet")
    );
    assert_eq!(
        planned[1].1.as_ref().unwrap().path(),
        dir.path().join("data (1).parquet")
    );
    assert!(planned
        .iter()
        .all(|(_, output)| !output.as_ref().unwrap().path().exists()));
    drop(planned);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn unicode_case_variants_keep_both_file_batch_outputs() {
    let dir = tempfile::tempdir().unwrap();
    let csv = dir.path().join("Äpfel.csv");
    let json = dir.path().join("äpfel.json");
    let csv_bytes = b"value\n111\n";
    let json_bytes = b"[{\"value\":222}]";
    std::fs::write(&csv, csv_bytes).unwrap();
    std::fs::write(&json, json_bytes).unwrap();
    let planned =
        plan_file_outputs(vec![csv.clone(), json.clone()], OutputFormat::Parquet).unwrap();
    let second_name = if cfg!(any(windows, target_os = "macos")) {
        "äpfel (1).parquet"
    } else {
        "äpfel.parquet"
    };
    assert_eq!(
        planned[0].1.as_ref().unwrap().path().file_name().unwrap(),
        "Äpfel.parquet"
    );
    assert_eq!(
        planned[1].1.as_ref().unwrap().path().file_name().unwrap(),
        second_name
    );
    let outputs = std::thread::scope(|scope| {
        let handles: Vec<_> = planned
            .iter()
            .map(|(input, output)| {
                scope.spawn(move || {
                    let output = output.as_ref().unwrap();
                    let path = output.path().to_path_buf();
                    let report =
                        iqleb_core::convert(input, output.path(), &Default::default(), |_| {})
                            .unwrap();
                    assert_eq!(report.rows, 1);
                    path
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .collect::<Vec<_>>()
    });
    for (index, expected) in [111, 222].into_iter().enumerate() {
        let decoded = dir.path().join(format!("decoded-{index}.json"));
        let options = iqleb_core::ConvertOptions {
            to: OutputFormat::Json,
            ..Default::default()
        };
        iqleb_core::convert(&outputs[index], &decoded, &options, |_| {}).unwrap();
        let value: serde_json::Value =
            serde_json::from_slice(&std::fs::read(decoded).unwrap()).unwrap();
        assert_eq!(value[0]["value"], expected);
    }
    assert_eq!(std::fs::read(&csv).unwrap(), csv_bytes);
    assert_eq!(std::fs::read(&json).unwrap(), json_bytes);
    drop(planned);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 6);
}

#[test]
fn unicode_case_variant_table_names_follow_platform_name_identity() {
    let dir = tempfile::tempdir().unwrap();
    let planned = plan_sheet_outputs(
        &dir.path().join("shop.db"),
        &["Товары".into(), "товары".into()],
        OutputFormat::Csv,
    )
    .unwrap();
    let second_name = if cfg!(any(windows, target_os = "macos")) {
        "shop-товары (1).csv"
    } else {
        "shop-товары.csv"
    };
    assert_eq!(
        planned[0].1.as_ref().unwrap().path().file_name().unwrap(),
        "shop-Товары.csv"
    );
    assert_eq!(
        planned[1].1.as_ref().unwrap().path().file_name().unwrap(),
        second_name
    );
    assert!(planned
        .iter()
        .all(|(_, output)| !output.as_ref().unwrap().path().exists()));
    drop(planned);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn a_partial_plan_releases_its_reservations_on_error() {
    let dir = tempfile::tempdir().unwrap();
    let full = dir.path().join("full");
    std::fs::create_dir(&full).unwrap();
    std::fs::write(full.join("data.parquet"), b"").unwrap();
    for n in 1..1000 {
        std::fs::write(full.join(format!("data ({n}).parquet")), b"").unwrap();
    }
    let error = plan_file_outputs(
        vec![dir.path().join("data.csv"), full.join("data.csv")],
        OutputFormat::Parquet,
    )
    .unwrap_err();
    assert_eq!(error.kind, "output-name-exhausted");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    assert_eq!(std::fs::read_dir(&full).unwrap().count(), 1000);
    let output = unique_output_path(&dir.path().join("data.csv"), OutputFormat::Parquet).unwrap();
    assert_eq!(output.path(), dir.path().join("data.parquet"));
}

#[test]
fn a_file_whose_output_cannot_be_reserved_leaves_the_rest_of_its_batch_reserved() {
    let dir = tempfile::tempdir().unwrap();
    let planned = plan_file_outputs(
        vec![
            dir.path().join("first.csv"),
            dir.path().join("missing/data.csv"),
            dir.path().join("last.csv"),
        ],
        OutputFormat::Parquet,
    )
    .unwrap();
    assert_eq!(planned.len(), 3);
    let (input, output) = &planned[1];
    assert_eq!(input, &dir.path().join("missing/data.csv"));
    let error = output.as_ref().unwrap_err();
    assert_eq!(error.kind, "output-reservation-failed");
    assert_eq!(
        error.fields["path"],
        dir.path().join("missing").display().to_string()
    );
    for name in ["first", "last"] {
        let again = unique_output_path(
            &dir.path().join(format!("{name}.csv")),
            OutputFormat::Parquet,
        )
        .unwrap();
        assert_eq!(again.path(), dir.path().join(format!("{name} (1).parquet")));
    }
    drop(planned);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn a_sheet_whose_output_name_is_too_long_is_shortened_and_the_others_keep_theirs() {
    let dir = tempfile::tempdir().unwrap();
    let book = dir.path().join("app.db");
    let planned = plan_sheet_outputs(
        &book,
        &["users".into(), "t".repeat(300), "orders".into()],
        OutputFormat::Csv,
    )
    .unwrap();
    assert_eq!(planned.len(), 3);
    assert_eq!(planned[1].0, "t".repeat(300));
    let long = planned[1].1.as_ref().unwrap().path();
    assert_eq!(long.file_name().unwrap().len(), 255);
    assert!(long.starts_with(dir.path()));
    for name in ["users", "orders"] {
        let again = plan_sheet_outputs(&book, &[name.to_owned()], OutputFormat::Csv)
            .unwrap()
            .remove(0)
            .1
            .unwrap();
        assert_eq!(again.path(), dir.path().join(format!("app-{name} (1).csv")));
    }
    drop(planned);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn a_reservation_failure_tags_its_os_detail_as_foreign() {
    let dir = tempfile::tempdir().unwrap();
    let error = unique_output_path(&dir.path().join("missing/data.csv"), OutputFormat::Parquet)
        .unwrap_err();
    assert_eq!(error.kind, "output-reservation-failed");
    assert!(!error.fields["detail"].is_empty());
    assert_eq!(
        error.fields.get("detailTag").map(String::as_str),
        Some("foreign")
    );
}

#[test]
fn conversion_failure_and_panic_release_without_empty_outputs() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("missing.csv");
    {
        let output = unique_output_path(&input, OutputFormat::Parquet).unwrap();
        assert!(iqleb_core::convert(&input, output.path(), &Default::default(), |_| {}).is_err());
    }
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    let panic = std::panic::catch_unwind(|| {
        let _output = unique_output_path(&input, OutputFormat::Parquet).unwrap();
        panic!("conversion worker unwound");
    });
    assert!(panic.is_err());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    let output = unique_output_path(&input, OutputFormat::Parquet).unwrap();
    assert_eq!(output.path(), dir.path().join("missing.parquet"));
}

#[test]
fn directory_aliases_share_one_reservation() {
    let dir = tempfile::tempdir().unwrap();
    let first = unique_output_path(&dir.path().join("data.csv"), OutputFormat::Parquet).unwrap();
    let second =
        unique_output_path(&dir.path().join("./data.json"), OutputFormat::Parquet).unwrap();
    assert_eq!(first.path().file_name().unwrap(), "data.parquet");
    assert_eq!(second.path().file_name().unwrap(), "data (1).parquet");
}

#[test]
fn in_flight_names_exhaust_the_range_and_drop_releases_it() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("data.csv");
    let outputs: Vec<_> = (0..1000)
        .map(|_| unique_output_path(&input, OutputFormat::Parquet).unwrap())
        .collect();
    let error = unique_output_path(&input, OutputFormat::Parquet).unwrap_err();
    assert_eq!(error.kind, "output-name-exhausted");
    assert_eq!(outputs[999].path(), dir.path().join("data (999).parquet"));
    drop(outputs);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    let output = unique_output_path(&input, OutputFormat::Parquet).unwrap();
    assert_eq!(output.path(), dir.path().join("data.parquet"));
}

#[test]
fn another_process_cannot_claim_an_active_reservation() {
    const INPUT_ENV: &str = "IQLEB_RESERVATION_TEST_INPUT";
    const EXPECTED_ENV: &str = "IQLEB_RESERVATION_TEST_EXPECTED";
    if let Some(input) = std::env::var_os(INPUT_ENV) {
        let input = PathBuf::from(input);
        let output = unique_output_path(&input, OutputFormat::Parquet).unwrap();
        assert_eq!(
            output.path(),
            input.with_file_name(std::env::var_os(EXPECTED_ENV).unwrap())
        );
        std::fs::write(output.path(), b"child output").unwrap();
        return;
    }
    for (input_name, expected) in [
        ("data.json", "data (1).parquet"),
        (
            "DATA.json",
            if cfg!(any(windows, target_os = "macos")) {
                "DATA (1).parquet"
            } else {
                "DATA.parquet"
            },
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let parent =
            unique_output_path(&dir.path().join("data.csv"), OutputFormat::Parquet).unwrap();
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "inputs::reservation_tests::another_process_cannot_claim_an_active_reservation",
                "--nocapture",
            ])
            .env(INPUT_ENV, dir.path().join(input_name))
            .env(EXPECTED_ENV, expected)
            .locked_output()
            .unwrap();
        assert!(
            child.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&child.stdout),
            String::from_utf8_lossy(&child.stderr)
        );
        assert!(!parent.path().exists());
        drop(parent);
        assert_eq!(
            std::fs::read(dir.path().join(expected)).unwrap(),
            b"child output"
        );
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}

#[test]
fn a_process_with_a_pending_reservation_keeps_its_staged_file_from_another_process_sweep() {
    const INPUT_ENV: &str = "IQLEB_SWEEP_TEST_INPUT";
    if let Some(input) = std::env::var_os(INPUT_ENV) {
        let output = unique_output_path(Path::new(&input), OutputFormat::Parquet).unwrap();
        drop(output);
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let parent = unique_output_path(&dir.path().join("a.csv"), OutputFormat::Parquet).unwrap();
    let staged = dir.path().join(".1a-2b-3c.iqleb-tmp");
    std::fs::write(&staged, b"in flight").unwrap();
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "inputs::reservation_tests::a_process_with_a_pending_reservation_keeps_its_staged_file_from_another_process_sweep",
            "--nocapture",
        ])
        .env(INPUT_ENV, dir.path().join("b.csv"))
        .locked_output()
        .unwrap();
    assert!(
        child.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&child.stdout),
        String::from_utf8_lossy(&child.stderr)
    );
    assert_eq!(std::fs::read(&staged).unwrap(), b"in flight");
    drop(parent);
}

#[test]
fn another_process_cannot_claim_a_unicode_case_variant_reservation() {
    const INPUT_ENV: &str = "IQLEB_UNICODE_RESERVATION_TEST_INPUT";
    const EXPECTED_ENV: &str = "IQLEB_UNICODE_RESERVATION_TEST_EXPECTED";
    if let Some(input) = std::env::var_os(INPUT_ENV) {
        let input = PathBuf::from(input);
        let output = unique_output_path(&input, OutputFormat::Parquet).unwrap();
        assert_eq!(
            output.path().file_name().unwrap(),
            std::env::var_os(EXPECTED_ENV).unwrap()
        );
        let output_path = output.path().to_path_buf();
        std::fs::write(&output_path, b"child output").unwrap();
        drop(output);
        assert!(output_path.exists());
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let parent = unique_output_path(&dir.path().join("Äpfel.csv"), OutputFormat::Parquet).unwrap();
    let expected = if cfg!(any(windows, target_os = "macos")) {
        "äpfel (1).parquet"
    } else {
        "äpfel.parquet"
    };
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "inputs::reservation_tests::another_process_cannot_claim_a_unicode_case_variant_reservation",
            "--nocapture",
        ])
        .env(INPUT_ENV, dir.path().join("äpfel.json"))
        .env(EXPECTED_ENV, expected)
        .locked_output()
        .unwrap();
    assert!(
        child.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&child.stdout),
        String::from_utf8_lossy(&child.stderr)
    );
    assert!(!parent.path().exists());
    drop(parent);
    let entries: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(
        entries,
        [std::ffi::OsString::from(expected)],
        "child stdout: {}\nchild stderr: {}",
        String::from_utf8_lossy(&child.stdout),
        String::from_utf8_lossy(&child.stderr)
    );
    assert_eq!(
        std::fs::read(dir.path().join(expected)).unwrap(),
        b"child output"
    );
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn the_next_plan_reclaims_what_an_exit_mid_batch_left() {
    const DIR_ENV: &str = "IQLEB_INTERRUPTED_BATCH_DIR";
    let inputs = |dir: &Path| ["a", "b", "c", "big"].map(|name| dir.join(format!("{name}.csv")));
    if let Some(dir) = std::env::var_os(DIR_ENV) {
        let planned =
            plan_file_outputs(inputs(Path::new(&dir)).to_vec(), OutputFormat::Jsonl).unwrap();
        let output = |index: usize| planned[index].1.as_ref().unwrap().path();
        let options = iqleb_core::ConvertOptions {
            to: OutputFormat::Jsonl,
            ..Default::default()
        };
        iqleb_core::convert(&planned[0].0, output(0), &options, |_| {}).unwrap();
        let _ = iqleb_core::convert(&planned[3].0, output(3), &options, |progress| {
            if progress.rows > 0 {
                std::process::exit(0);
            }
        });
        panic!("big.csv finished converting before it reported a written row");
    }
    let dir = tempfile::tempdir().unwrap();
    for name in ["a", "b", "c"] {
        std::fs::write(dir.path().join(format!("{name}.csv")), "value\n1\n").unwrap();
    }
    let rows: String = (0..400_000)
        .map(|row| format!("{row},name {row}\n"))
        .collect();
    std::fs::write(dir.path().join("big.csv"), format!("id,name\n{rows}")).unwrap();
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "inputs::reservation_tests::the_next_plan_reclaims_what_an_exit_mid_batch_left",
            "--nocapture",
        ])
        .env(DIR_ENV, dir.path())
        .locked_output()
        .unwrap();
    assert!(
        child.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&child.stdout),
        String::from_utf8_lossy(&child.stderr)
    );
    let leftovers = || {
        let mut names: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.ends_with(".iqleb-reserve") || name.ends_with(".iqleb-tmp"))
            .collect();
        names.sort();
        names
    };
    let left = leftovers();
    let count = |suffix: &str| left.iter().filter(|name| name.ends_with(suffix)).count();
    assert_eq!(
        (count(".iqleb-reserve"), count(".iqleb-tmp")),
        (4, 1),
        "{left:?}"
    );
    for name in &left {
        age(&dir.path().join(name));
    }
    let planned = plan_file_outputs(inputs(dir.path()).to_vec(), OutputFormat::Jsonl).unwrap();
    let names: Vec<String> = planned
        .iter()
        .map(|(_, output)| {
            let path = output.as_ref().unwrap().path();
            path.file_name().unwrap().to_string_lossy().into_owned()
        })
        .collect();
    assert_eq!(names, ["a (1).jsonl", "b.jsonl", "c.jsonl", "big.jsonl"]);
    drop(planned);
    assert_eq!(leftovers(), Vec::<String>::new());
}

#[test]
fn a_reservation_directory_of_an_earlier_version_is_skipped_without_being_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("data.csv");
    let output = unique_output_path(&input, OutputFormat::Parquet).unwrap();
    let marker = output.marker.as_ref().unwrap().path().to_path_buf();
    drop(output);
    std::fs::create_dir(&marker).unwrap();
    let next = unique_output_path(&input, OutputFormat::Parquet).unwrap();
    assert_eq!(next.path(), dir.path().join("data (1).parquet"));
    drop(next);
    assert!(marker.is_dir());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn a_single_file_reservation_reclaims_files_no_process_holds() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("data.csv");
    let output = unique_output_path(&input, OutputFormat::Parquet).unwrap();
    let marker = output.marker.as_ref().unwrap().path().to_path_buf();
    drop(output);
    std::fs::write(&marker, b"").unwrap();
    age(&marker);
    let staged = dir.path().join(".1f-0-2a.iqleb-tmp");
    std::fs::write(&staged, b"partial").unwrap();
    age(&staged);
    std::fs::write(dir.path().join("IQLEB-case-probe-1.iqleb-tmp"), b"").unwrap();
    let next = unique_output_path(&input, OutputFormat::Parquet).unwrap();
    assert_eq!(next.path(), dir.path().join("data.parquet"));
    drop(next);
    let left: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(left, ["IQLEB-case-probe-1.iqleb-tmp"]);
}

#[test]
fn a_dropped_pending_lock_is_free_while_a_duplicate_descriptor_is_open() {
    let dir = tempfile::tempdir().unwrap();
    let pending = pending_lock(dir.path()).unwrap().unwrap();
    let _inherited = pending.0.try_clone().unwrap();
    drop(pending);
    assert!(iqleb_core::SweepGate::enter(dir.path()).is_some());
}

#[test]
fn concurrent_requests_preserve_both_same_basename_outputs() {
    let dir = tempfile::tempdir().unwrap();
    let csv = dir.path().join("data.csv");
    let json = dir.path().join("data.json");
    std::fs::write(&csv, "value\n111\n").unwrap();
    std::fs::write(&json, "[{\"value\":222}]").unwrap();
    let barrier = std::sync::Barrier::new(2);
    let outputs = std::thread::scope(|scope| {
        let handles: Vec<_> = [&csv, &json]
            .into_iter()
            .map(|input| {
                let barrier = &barrier;
                scope.spawn(move || {
                    let output = unique_output_path(input, OutputFormat::Parquet);
                    barrier.wait();
                    let output = output.unwrap();
                    iqleb_core::convert(input, output.path(), &Default::default(), |_| {}).unwrap();
                    output
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap())
            .collect::<Vec<_>>()
    });
    assert_ne!(
        outputs[0].path(),
        outputs[1].path(),
        "two successful jobs need two files"
    );
    for (index, expected) in [111, 222].into_iter().enumerate() {
        let decoded = dir.path().join(format!("decoded-{index}.json"));
        let options = iqleb_core::ConvertOptions {
            to: OutputFormat::Json,
            ..Default::default()
        };
        iqleb_core::convert(outputs[index].path(), &decoded, &options, |_| {}).unwrap();
        let value: serde_json::Value =
            serde_json::from_slice(&std::fs::read(decoded).unwrap()).unwrap();
        assert_eq!(value[0]["value"], expected);
    }
    drop(outputs);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 6);
}

#[test]
fn sheet_case_variants_follow_platform_name_identity() {
    let dir = tempfile::tempdir().unwrap();
    let planned = plan_sheet_outputs(
        &dir.path().join("book.xlsx"),
        &["Sheet1".into(), "SHEET1".into()],
        OutputFormat::Parquet,
    )
    .unwrap();
    let second = if cfg!(any(windows, target_os = "macos")) {
        "book-SHEET1 (1).parquet"
    } else {
        "book-SHEET1.parquet"
    };
    assert_eq!(
        planned[1].1.as_ref().unwrap().path(),
        dir.path().join(second)
    );
}

#[test]
fn unicode_reservation_markers_follow_platform_name_identity() {
    let upper = std::ffi::OsStr::new("Äpfel.parquet");
    let lower = std::ffi::OsStr::new("äpfel.parquet");
    if cfg!(any(windows, target_os = "macos")) {
        assert_eq!(
            reservation_key(Path::new(upper)),
            reservation_key(Path::new(lower))
        );
        assert_eq!(marker_name(upper), marker_name(lower));
    } else {
        assert_ne!(
            reservation_key(Path::new(upper)),
            reservation_key(Path::new(lower))
        );
        assert_ne!(marker_name(upper), marker_name(lower));
    }
}

#[test]
fn composed_and_decomposed_sheet_names_are_numbered_only_on_macos() {
    let dir = tempfile::tempdir().unwrap();
    let planned = plan_sheet_outputs(
        &dir.path().join("book.xlsx"),
        &["caf\u{e9}".into(), "cafe\u{301}".into()],
        OutputFormat::Parquet,
    )
    .unwrap();
    let second = if cfg!(target_os = "macos") {
        "book-cafe\u{301} (1).parquet"
    } else {
        "book-cafe\u{301}.parquet"
    };
    assert_eq!(
        planned[1].1.as_ref().unwrap().path(),
        dir.path().join(second)
    );
}

#[test]
fn normalized_reservation_markers_follow_platform_name_identity() {
    let composed = std::ffi::OsStr::new("Caf\u{c9}.parquet");
    let decomposed = std::ffi::OsStr::new("cafe\u{301}.parquet");
    assert_eq!(
        marker_name(composed) == marker_name(decomposed),
        cfg!(target_os = "macos")
    );
}

#[test]
fn ascii_reservation_marker_name_is_unchanged() {
    assert_eq!(
        marker_name(std::ffi::OsStr::new("data.parquet")),
        ".1fe9067842b8f887.iqleb-reserve"
    );
}

#[test]
#[cfg(windows)]
fn non_unicode_reservation_components_keep_native_units() {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    let path = PathBuf::from(std::ffi::OsString::from_wide(&[0x0041, 0xd800, 0x00c4]));
    let actual: Vec<_> = reservation_key(&path).as_os_str().encode_wide().collect();
    assert_eq!(actual, [0x0061, 0xd800, 0x00c4]);
}

#[test]
fn past_999_collisions_refuses_without_overwriting() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("data.csv");
    let base = dir.path().join("data.parquet");
    std::fs::write(&base, b"preserved").unwrap();
    for n in 1..1000 {
        std::fs::write(dir.path().join(format!("data ({n}).parquet")), b"preserved").unwrap();
    }

    let error = unique_output_path(&input, OutputFormat::Parquet).unwrap_err();
    assert_eq!(error.kind, "output-name-exhausted");
    assert_eq!(error.fields["limit"], "1000");
    assert_eq!(error.fields["path"], base.display().to_string());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1000);
    for entry in std::fs::read_dir(dir.path()).unwrap() {
        assert_eq!(std::fs::read(entry.unwrap().path()).unwrap(), b"preserved");
    }
}

fn dir_with_user_files_and_abandoned_artifacts(
) -> (tempfile::TempDir, PathBuf, [(PathBuf, Vec<u8>); 2]) {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("data.csv");
    std::fs::write(&input, "value\n17\n").unwrap();
    let export = dir.path().join(".archive.iqleb-tmp");
    iqleb_core::convert(
        &input,
        &export,
        &iqleb_core::ConvertOptions {
            to: OutputFormat::Json,
            ..Default::default()
        },
        |_| {},
    )
    .unwrap();
    let notes = dir.path().join(".notes.iqleb-reserve");
    std::fs::write(&notes, b"USER NOTES").unwrap();
    for (name, bytes) in [
        (".1f-0-2a.iqleb-tmp", &b"partial"[..]),
        (".0123456789abcdef.iqleb-reserve", b""),
    ] {
        std::fs::write(dir.path().join(name), bytes).unwrap();
        age(&dir.path().join(name));
    }
    let kept = [export, notes].map(|path| {
        let bytes = std::fs::read(&path).unwrap();
        (path, bytes)
    });
    (dir, input, kept)
}

fn assert_only_user_files_remain(dir: &Path, kept: &[(PathBuf, Vec<u8>)]) {
    for (path, bytes) in kept {
        assert_eq!(&std::fs::read(path).unwrap(), bytes, "{}", path.display());
    }
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [".archive.iqleb-tmp", ".notes.iqleb-reserve", "data.csv"]
    );
}

#[test]
fn a_single_file_plan_keeps_user_files_that_only_look_like_artifacts() {
    let (dir, input, kept) = dir_with_user_files_and_abandoned_artifacts();
    drop(unique_output_path(&input, OutputFormat::Parquet).unwrap());
    assert_only_user_files_remain(dir.path(), &kept);
}

#[test]
fn a_file_batch_plan_keeps_user_files_that_only_look_like_artifacts() {
    let (dir, input, kept) = dir_with_user_files_and_abandoned_artifacts();
    drop(plan_file_outputs(vec![input], OutputFormat::Parquet).unwrap());
    assert_only_user_files_remain(dir.path(), &kept);
}

#[test]
fn a_sheet_plan_keeps_user_files_that_only_look_like_artifacts() {
    let (dir, input, kept) = dir_with_user_files_and_abandoned_artifacts();
    drop(plan_sheet_outputs(&input, &["Sheet1".to_string()], OutputFormat::Parquet).unwrap());
    assert_only_user_files_remain(dir.path(), &kept);
}

fn csv_input(dir: &Path) -> PathBuf {
    let input = dir.join("data.csv");
    std::fs::write(&input, "n\n17\n").unwrap();
    input
}

fn assert_external_bytes_survive(dir: &Path, output: &Path) {
    assert_eq!(std::fs::read(output).unwrap(), b"OTHER WRITER");
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let mut expected = vec![
        "data.csv".to_string(),
        output.file_name().unwrap().to_string_lossy().into_owned(),
    ];
    expected.sort();
    assert_eq!(names, expected);
}

fn jsonl_options() -> iqleb_core::ConvertOptions {
    iqleb_core::ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    }
}

fn run_sink_against_external_writer(planned: Vec<(PathBuf, Reservation)>, dir: &Path) {
    let known = crate::known_outputs::KnownOutputs::default();
    let cancellation = iqleb_core::ConversionCancellation::new();
    let sink = crate::commands::batch::BatchSink {
        known: &known,
        cancellation: &cancellation,
        emit: &|_| {},
    };
    let (input, reservation) = &planned[0];
    let output = reservation.as_ref().unwrap().path().to_path_buf();
    std::fs::write(&output, b"OTHER WRITER").unwrap();
    let outcome = sink.convert(0, "data.csv".into(), input, reservation, &jsonl_options());
    assert!(!outcome.converted());
    assert_eq!(
        known.lookup(&output.display().to_string()),
        crate::known_outputs::OutputLookup::Unknown
    );
    drop(planned);
    assert_external_bytes_survive(dir, &output);
}

#[test]
fn single_conversion_preserves_a_destination_created_after_reservation() {
    let dir = tempfile::tempdir().unwrap();
    let input = csv_input(dir.path());
    let reserved = unique_output_path(&input, OutputFormat::Jsonl).unwrap();
    let output = reserved.path().to_path_buf();
    let error = crate::publish::convert_reserved(
        &input,
        reserved.path(),
        &jsonl_options(),
        &iqleb_core::ConversionCancellation::new(),
        |_| std::fs::write(&output, b"OTHER WRITER").unwrap(),
    )
    .unwrap_err();
    assert!(error.is_destination_occupied(), "{error}");
    drop(reserved);
    assert_external_bytes_survive(dir.path(), &output);
}

#[test]
fn file_batch_preserves_a_destination_created_after_reservation() {
    let dir = tempfile::tempdir().unwrap();
    let input = csv_input(dir.path());
    let planned = plan_file_outputs(vec![input], OutputFormat::Jsonl).unwrap();
    run_sink_against_external_writer(planned, dir.path());
}

#[test]
fn sheet_batch_preserves_a_destination_created_after_reservation() {
    let dir = tempfile::tempdir().unwrap();
    let input = csv_input(dir.path());
    let sheets = plan_sheet_outputs(&input, &["data".to_string()], OutputFormat::Jsonl).unwrap();
    let planned = sheets
        .into_iter()
        .map(|(_, reservation)| (input.clone(), reservation))
        .collect();
    run_sink_against_external_writer(planned, dir.path());
}

#[cfg(unix)]
mod open_file_limit {
    use super::*;

    const CASE_ENV: &str = "IQLEB_OPEN_FILE_LIMIT_CASE";
    const DIR_ENV: &str = "IQLEB_OPEN_FILE_LIMIT_DIR";

    fn run_under_limit(test: &str, limit: u32, case: &str, dir: &Path) {
        let child = std::process::Command::new("sh")
            .args(["-c", &format!("ulimit -n {limit}; exec \"$0\" \"$@\"")])
            .arg(std::env::current_exe().unwrap())
            .args([
                "--exact",
                &format!("inputs::reservation_tests::open_file_limit::{test}"),
                "--nocapture",
            ])
            .env(CASE_ENV, case)
            .env(DIR_ENV, dir)
            .stdin(std::process::Stdio::null())
            .locked_output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&child.stdout);
        assert!(
            child.status.success() && stdout.contains("1 passed"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&child.stderr)
        );
    }

    fn child_dir(case: &str) -> Option<PathBuf> {
        (std::env::var(CASE_ENV).ok()? == case)
            .then(|| PathBuf::from(std::env::var_os(DIR_ENV).unwrap()))
    }

    #[test]
    fn a_batch_larger_than_the_open_file_limit_converts_every_file() {
        const FILES: usize = 400;
        if let Some(dir) = child_dir("batch") {
            let inputs = (0..FILES)
                .map(|i| dir.join(format!("f{i:04}.csv")))
                .collect();
            let planned = plan_file_outputs(inputs, OutputFormat::Json).unwrap();
            let items: Vec<_> = planned.into_iter().enumerate().collect();
            let known = crate::known_outputs::KnownOutputs::default();
            let cancellation = iqleb_core::ConversionCancellation::new();
            let sink = crate::commands::batch::BatchSink {
                known: &known,
                cancellation: &cancellation,
                emit: &|_| {},
            };
            let options = iqleb_core::ConvertOptions {
                to: OutputFormat::Json,
                ..Default::default()
            };
            let outcomes = iqleb_core::map_conversions(&items, 4, |(i, (input, output))| {
                sink.convert(*i, input.display().to_string(), input, output, &options)
            });
            let failed: Vec<_> = outcomes
                .iter()
                .filter(|outcome| !outcome.converted())
                .map(|outcome| serde_json::to_string(outcome).unwrap())
                .collect();
            assert_eq!(failed.len(), 0, "{:?}", failed.first());
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        for i in 0..FILES {
            std::fs::write(dir.path().join(format!("f{i:04}.csv")), "x,y\n1,2\n").unwrap();
        }
        run_under_limit(
            "a_batch_larger_than_the_open_file_limit_converts_every_file",
            256,
            "batch",
            dir.path(),
        );
        for i in 0..FILES {
            assert!(dir.path().join(format!("f{i:04}.json")).is_file());
        }
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2 * FILES);
    }

    #[test]
    fn a_limit_below_the_worker_floor_refuses_the_batch_naming_the_limit() {
        if let Some(dir) = child_dir("refuse") {
            let error = plan_file_outputs(vec![dir.join("a.csv")], OutputFormat::Json).unwrap_err();
            assert_eq!(error.kind, "output-reservation-failed");
            assert!(error.message.contains("open-file limit is 32"));
            assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        run_under_limit(
            "a_limit_below_the_worker_floor_refuses_the_batch_naming_the_limit",
            32,
            "refuse",
            dir.path(),
        );
    }

    #[cfg(target_os = "linux")]
    fn refuse_plan_under_limit(test: &str, keep_subfolders: bool) {
        use crate::commands::convert_plan::{PlanItem, PlanTemplate};

        if let Some(dir) = child_dir("plan") {
            let root = dir.join("in");
            let out = dir.join("out");
            let folders = crate::known_folders::KnownFolders::default();
            folders.record(&out);
            let saving = serde_json::from_value::<saving::SavingArgs>(
                serde_json::json!({ "folder": out.display().to_string() }),
            )
            .unwrap()
            .planned(&folders)
            .unwrap();
            let items = [PlanItem {
                input: root.join("sub/a.csv").display().to_string(),
                to: "json".into(),
            }];
            let mirror = keep_subfolders.then(|| mirror::MirrorArgs {
                root: root.display().to_string(),
            });
            let template = PlanTemplate {
                codec: "snappy".into(),
                row_group_size: 122_880,
                jobs: 1,
                ..Default::default()
            };
            let sink = crate::commands::batch::BatchSink {
                known: &crate::known_outputs::KnownOutputs::default(),
                cancellation: &iqleb_core::ConversionCancellation::new(),
                emit: &|_| panic!("a file was converted"),
            };
            let error = template
                .convert(&items, &saving, mirror.as_ref(), &sink, &|_| {})
                .expect_err("the plan is refused");
            assert_eq!(error.kind, "output-reservation-failed");
            assert!(error.message.contains("open-file limit is 32"));
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("in/sub");
        let out = dir.path().join("out");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::create_dir(&out).unwrap();
        std::fs::write(sub.join("a.csv"), "x,y\n1,2\n").unwrap();
        run_under_limit(test, 32, "plan", dir.path());
        assert_eq!(std::fs::read_dir(&out).unwrap().count(), 0);
        assert_eq!(std::fs::read_dir(&sub).unwrap().count(), 1);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_plan_under_a_limit_below_the_worker_floor_is_refused_before_any_output() {
        refuse_plan_under_limit(
            "a_plan_under_a_limit_below_the_worker_floor_is_refused_before_any_output",
            false,
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_plan_keeping_subfolders_under_a_limit_below_the_worker_floor_is_refused_before_any_output()
    {
        refuse_plan_under_limit(
            "a_plan_keeping_subfolders_under_a_limit_below_the_worker_floor_is_refused_before_any_output",
            true,
        );
    }

    #[test]
    fn another_process_cannot_take_a_name_a_planned_batch_reserved() {
        if let Some(dir) = child_dir("claim") {
            let output = unique_output_path(&dir.join("data.csv"), OutputFormat::Json).unwrap();
            assert_eq!(output.path(), dir.join("data (1).json"));
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let planned =
            plan_file_outputs(vec![dir.path().join("data.csv")], OutputFormat::Json).unwrap();
        assert_eq!(
            planned[0].1.as_ref().unwrap().path(),
            dir.path().join("data.json")
        );
        run_under_limit(
            "another_process_cannot_take_a_name_a_planned_batch_reserved",
            1024,
            "claim",
            dir.path(),
        );
        drop(planned);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_sheet_fanout_under_a_limit_below_the_worker_floor_is_refused_before_any_output() {
        if let Some(dir) = child_dir("fanout") {
            let sheets = ["first".to_string(), "second".to_string()];
            let error = saving::Saving::default()
                .fanout(&dir.join("book.xlsx"), &sheets, OutputFormat::Csv)
                .unwrap_err();
            assert_eq!(error.kind, "output-reservation-failed");
            assert!(error.message.contains("open-file limit is 32"));
            assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        run_under_limit(
            "a_sheet_fanout_under_a_limit_below_the_worker_floor_is_refused_before_any_output",
            32,
            "fanout",
            dir.path(),
        );
    }
}

mod name_length {
    use super::*;

    fn name_of(output: &ReservedOutput) -> String {
        output
            .path()
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .to_string()
    }

    fn table_names() -> Vec<String> {
        (0..1200)
            .map(|i| format!("{}{i:04}", "t".repeat(250)))
            .collect()
    }

    fn planned_names(dir: &Path) -> Vec<String> {
        let planned =
            plan_sheet_outputs(&dir.join("book.sqlite"), &table_names(), OutputFormat::Csv)
                .unwrap();
        planned
            .iter()
            .map(|(_, output)| name_of(output.as_ref().unwrap()))
            .collect()
    }

    #[test]
    fn an_existing_255_byte_output_gets_a_free_name_that_converts() {
        let dir = tempfile::tempdir().unwrap();
        let stem = "a".repeat(247);
        let input = dir.path().join(format!("{stem}.csv"));
        std::fs::write(&input, "x\n1\n").unwrap();
        std::fs::write(dir.path().join(format!("{stem}.parquet")), b"keep").unwrap();
        let output = unique_output_path(&input, OutputFormat::Parquet).unwrap();
        let name = name_of(&output);
        assert!(name.len() <= 255, "{}", name.len());
        assert!(name.ends_with(" (1).parquet"));
        iqleb_core::convert(&input, output.path(), &Default::default(), |_| {}).unwrap();
        assert!(output.path().is_file());
    }

    #[test]
    fn a_long_table_name_fans_out_under_a_shortened_name_that_converts() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("book.sqlite");
        let sheets = vec!["t".repeat(250), "ok".to_string()];
        let planned = plan_sheet_outputs(&input, &sheets, OutputFormat::Csv).unwrap();
        let long = planned[0].1.as_ref().unwrap();
        assert!(name_of(long).len() <= 255);
        assert!(name_of(long).ends_with(".csv"));
        std::fs::write(long.path(), "x\n").unwrap();
        assert_eq!(name_of(planned[1].1.as_ref().unwrap()), "book-ok.csv");
    }

    #[test]
    fn twelve_hundred_tables_sharing_a_long_prefix_get_distinct_deterministic_names() {
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let names = planned_names(first.path());
        assert_eq!(names, planned_names(second.path()));
        assert!(names.iter().all(|name| name.len() <= 255));
        assert_eq!(names.iter().collect::<HashSet<_>>().len(), 1200);
    }

    #[test]
    fn shortening_never_splits_a_character() {
        let dir = tempfile::tempdir().unwrap();
        for width in ["é", "日", "😀"] {
            let input = dir.path().join(format!("{}.csv", width.repeat(60)));
            let sheets = vec![width.repeat(200)];
            let planned = plan_sheet_outputs(&input, &sheets, OutputFormat::Csv).unwrap();
            let name = name_of(planned[0].1.as_ref().unwrap());
            assert!(
                name_units(&name) <= MAX_NAME_UNITS,
                "{width} {}",
                name_units(&name)
            );
            assert!(name.ends_with(".csv"));
            assert!(name.starts_with(width));
        }
    }

    #[test]
    fn ordinary_names_are_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        for stem in ["a", "é", "日本語", "😀"] {
            for len in 1..=20 {
                let input = dir.path().join(format!("{}.csv", stem.repeat(len)));
                let output = unique_output_path(&input, OutputFormat::Parquet).unwrap();
                assert_eq!(output.path(), input.with_extension("parquet"));
            }
        }
        for len in 1..=247 {
            let input = dir.path().join(format!("{}.csv", "a".repeat(len)));
            let output = unique_output_path(&input, OutputFormat::Parquet).unwrap();
            assert_eq!(output.path(), input.with_extension("parquet"));
        }
        let book = dir.path().join("book.xlsx");
        let sheets = vec!["Sheet1".to_string(), "Q1 Sales".to_string()];
        let planned = plan_sheet_outputs(&book, &sheets, OutputFormat::Csv).unwrap();
        assert_eq!(name_of(planned[0].1.as_ref().unwrap()), "book-Sheet1.csv");
        assert_eq!(name_of(planned[1].1.as_ref().unwrap()), "book-Q1 Sales.csv");
    }
}

#[test]
fn a_held_folder_gate_refuses_the_reservation_without_holding_up_others() {
    let held_dir = tempfile::tempdir().unwrap();
    let free_dir = tempfile::tempdir().unwrap();
    let _held =
        iqleb_core::SweepGate::enter(&std::fs::canonicalize(held_dir.path()).unwrap()).unwrap();
    let input = held_dir.path().join("data.csv");
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        sender
            .send(unique_output_path(&input, OutputFormat::Parquet).map(drop))
            .unwrap();
    });
    std::thread::sleep(std::time::Duration::from_millis(200));
    let other = free_dir.path().join("data.csv");
    let (other_sender, other_receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        other_sender
            .send(unique_output_path(&other, OutputFormat::Parquet).map(drop))
            .unwrap();
    });
    other_receiver
        .recv_timeout(std::time::Duration::from_secs(30))
        .unwrap()
        .unwrap();
    assert!(receiver.try_recv().is_err());
    let refusal = receiver
        .recv_timeout(std::time::Duration::from_secs(30))
        .unwrap()
        .unwrap_err();
    assert_eq!(refusal.kind, AppErrorKind::OutputReservationFailed.as_str());
}

#[test]
fn a_batch_into_a_held_folder_is_refused_without_waiting_once_per_file() {
    let dir = tempfile::tempdir().unwrap();
    let _held = iqleb_core::SweepGate::enter(&std::fs::canonicalize(dir.path()).unwrap()).unwrap();
    let inputs: Vec<_> = (0..100)
        .map(|n| dir.path().join(format!("data{n}.csv")))
        .collect();
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let planned = plan_file_outputs(inputs, OutputFormat::Parquet).unwrap();
        let refused = planned.iter().filter(|(_, output)| output.is_err()).count();
        sender.send(refused).unwrap();
    });
    assert_eq!(
        receiver.recv_timeout(std::time::Duration::from_secs(60)),
        Ok(100)
    );
}
