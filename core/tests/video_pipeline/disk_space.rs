use iqleb_core::video::{planned_output_bytes, DiskSpace, SystemDiskSpace, UnknownDiskSpace};

use super::support::*;

fn planned(input: &std::path::Path) -> u64 {
    planned_output_bytes(std::fs::metadata(input).unwrap().len())
}

#[test]
fn free_space_below_the_planned_output_is_refused_before_anything_is_staged() {
    let (dir, input, output) = prepare(&standard_info(), &standard_packets(30, false), &[]);
    let needed = planned(&input);
    let disk = FakeDisk(Some(needed - 1));
    let run = Run {
        disk: &disk,
        ..Run::default()
    };
    let mut muxer = TestMuxer::new();
    let error = run
        .execute_file(&input, &output, &mut muxer, |_| {})
        .unwrap_err();

    assert_eq!(error.kind(), "video-disk-space");
    assert_eq!(
        error.to_string(),
        format!(
            "Converting '{}' needs about 1.0 MiB of free disk space for '{}', and only 1.0 MiB is free. Free disk space or choose another folder, then try again.",
            input.display(),
            output.display()
        )
    );
    assert!(muxer.begun.is_none());
    assert_eq!(names(dir.path()), ["in.tv"]);
}

#[test]
fn free_space_equal_to_the_planned_output_converts() {
    let (_dir, input, output) = prepare(&standard_info(), &standard_packets(30, false), &[]);
    let disk = FakeDisk(Some(planned(&input)));
    let run = Run {
        disk: &disk,
        ..Run::default()
    };

    run.execute_file(&input, &output, &mut TestMuxer::new(), |_| {})
        .unwrap();
}

#[test]
fn the_default_probe_reports_unknown() {
    assert_eq!(UnknownDiskSpace.available(std::path::Path::new(".")), None);
}

#[test]
fn the_system_probe_reads_the_free_bytes_of_an_existing_folder() {
    let dir = tempfile::tempdir().unwrap();

    assert!(SystemDiskSpace
        .available(dir.path())
        .is_some_and(|free| free > 0));
}

#[test]
fn the_system_probe_reports_unknown_for_a_missing_folder() {
    let dir = tempfile::tempdir().unwrap();

    assert_eq!(SystemDiskSpace.available(&dir.path().join("absent")), None);
}
