#![cfg(unix)]

use std::os::unix::fs::MetadataExt;
use std::path::Path;

use super::{space_on, Volume};

const FREE: u64 = 4096;

fn volume(mount_point: &Path, total: u64, available: u64) -> Volume {
    Volume {
        mount_point: mount_point.to_path_buf(),
        total,
        available,
    }
}

#[test]
fn a_folder_reads_the_volume_that_holds_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();

    assert_eq!(
        space_on(&[volume(&root, 2 * FREE, FREE)], dir.path()),
        Some(FREE)
    );
}

#[test]
fn a_folder_on_an_unlisted_volume_is_unknown() {
    let root = Path::new("/");
    let unlisted = Path::new("/dev");
    assert_ne!(
        root.metadata().unwrap().dev(),
        unlisted.metadata().unwrap().dev()
    );

    assert_eq!(space_on(&[volume(root, 2 * FREE, FREE)], unlisted), None);
}

#[test]
fn a_folder_reads_its_volume_wherever_that_volume_is_listed() {
    let dir = tempfile::tempdir().unwrap();
    let listed = dir.path().join("listed");
    let output = dir.path().join("output");
    std::fs::create_dir(&listed).unwrap();
    std::fs::create_dir(&output).unwrap();

    assert_eq!(
        space_on(&[volume(&listed, 2 * FREE, FREE)], &output),
        Some(FREE)
    );
}

#[test]
fn a_folder_reads_the_volume_above_it_before_another_mount_of_the_same_device() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let limited = root.join("limited");
    let output = root.join("output");
    std::fs::create_dir(&limited).unwrap();
    std::fs::create_dir(&output).unwrap();
    let volumes = [volume(&root, 2 * FREE, FREE), volume(&limited, FREE, 0)];

    assert_eq!(space_on(&volumes, &output), Some(FREE));
    assert_eq!(space_on(&volumes, &limited), Some(0));
}

#[test]
fn a_folder_with_no_listed_volume_above_it_reads_the_most_space_its_device_reports() {
    let dir = tempfile::tempdir().unwrap();
    let whole = dir.path().join("whole");
    let limited = dir.path().join("limited");
    let output = dir.path().join("output");
    for folder in [&whole, &limited, &output] {
        std::fs::create_dir(folder).unwrap();
    }
    let volumes = [volume(&whole, 2 * FREE, FREE), volume(&limited, FREE, 0)];

    assert_eq!(space_on(&volumes, &output), Some(FREE));
}

#[test]
fn a_volume_that_reports_no_size_is_unknown() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();

    assert_eq!(space_on(&[volume(&root, 0, 0)], dir.path()), None);
}
