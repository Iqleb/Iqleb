use crate::common;

use common::{iqleb, run_in, stderr_of, write_file};

#[test]
fn a_name_collision_of_two_files_advises_another_name_or_folder() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "sales.csv", "id\n1\n");
    write_file(dir.path(), "sales.tsv", "id\tq\n7\t8\n");
    let output = run_in(
        dir.path(),
        &["convert", "sales.csv", "sales.tsv", "--to", "json"],
    );
    let stderr = stderr_of(&output);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains("Convert one of them on its own with another name (-o) or another folder (--output-dir)."),
        "{stderr}"
    );
}

#[test]
fn a_fan_out_collision_of_two_files_advises_only_another_folder() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["scan.bmp", "scan.png"] {
        crate::images_support::write_image(
            dir.path(),
            name,
            &crate::images_support::flat(8, [200, 30, 30, 255]),
        );
    }
    let output = iqleb()
        .current_dir(dir.path())
        .args(["convert", "scan.bmp", "scan.png"])
        .args(["--page", "all", "--to", "jpg"])
        .output()
        .unwrap();
    let stderr = stderr_of(&output);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains("Convert one of them on its own with another folder (--output-dir)."),
        "{stderr}"
    );
}
