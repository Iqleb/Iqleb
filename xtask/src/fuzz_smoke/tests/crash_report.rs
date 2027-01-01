use crate::fuzz_smoke::summary::{crash_report, CrashClass, Stats, TargetResult};

fn result(crashes: usize, unsaved: usize) -> TargetResult {
    TargetResult {
        target: "avro_read".into(),
        seconds: 1,
        seeds: 1,
        stats: Stats::default(),
        crashes: vec![CrashClass::Panic; crashes],
        unsaved,
    }
}

#[test]
fn saved_crashes_name_the_artifact_directory_only() {
    let report = crash_report(&[result(1, 0), result(1, 0)], "somewhere");
    assert!(report.starts_with("2 crash(es) found;"), "{report}");
    assert!(report.contains("in somewhere."), "{report}");
    assert!(!report.contains("left no input file"), "{report}");
}

#[test]
fn a_crash_that_left_no_input_file_is_said_to_be_unsaved() {
    let report = crash_report(&[result(1, 1), result(2, 0)], "somewhere");
    assert!(report.starts_with("3 crash(es) found;"), "{report}");
    assert!(report.contains("1 of them left no input file"), "{report}");
    assert!(report.contains("Rust panic does on Windows"), "{report}");
}
