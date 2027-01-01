use std::path::Path;

use iqleb_core::video::{
    planned_output_bytes, warnings, UnknownDiskSpace, VideoWarning, LARGE_FILE_BYTES,
};

use super::support::*;

const OUTPUT: &str = "folder/out.mkv";

#[test]
fn a_small_file_with_room_to_spare_warns_of_nothing() {
    let disk = FakeDisk(Some(planned_output_bytes(1 << 20) * 2));

    assert!(warnings(1 << 20, Path::new(OUTPUT), &disk).is_empty());
}

#[test]
fn an_unknown_free_size_warns_of_nothing() {
    assert!(warnings(1 << 20, Path::new(OUTPUT), &UnknownDiskSpace).is_empty());
}

#[test]
fn free_space_under_twice_the_output_warns_before_the_run() {
    let needed = planned_output_bytes(1 << 20);
    let disk = FakeDisk(Some(needed * 2 - 1));

    assert_eq!(
        warnings(1 << 20, Path::new(OUTPUT), &disk),
        [VideoWarning::LowDisk {
            needed,
            available: needed * 2 - 1
        }]
    );
}

#[test]
fn a_file_at_the_large_threshold_warns_and_one_below_does_not() {
    let disk = FakeDisk(None);

    assert_eq!(
        warnings(LARGE_FILE_BYTES, Path::new(OUTPUT), &disk),
        [VideoWarning::LargeFile {
            bytes: LARGE_FILE_BYTES
        }]
    );
    assert!(warnings(LARGE_FILE_BYTES - 1, Path::new(OUTPUT), &disk).is_empty());
}

#[test]
fn the_warnings_read_as_sentences() {
    assert_eq!(
        VideoWarning::LargeFile {
            bytes: LARGE_FILE_BYTES
        }
        .to_string(),
        "This file is 4.0 GiB; copying it takes a while."
    );
    assert_eq!(
        VideoWarning::LowDisk {
            needed: 1,
            available: 1
        }
        .code(),
        "video-low-disk"
    );
}
