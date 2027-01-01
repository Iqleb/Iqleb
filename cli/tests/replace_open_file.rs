use crate::common;

use common::{iqleb, stderr_of, stdout_of, write_file};
use std::os::windows::fs::OpenOptionsExt;

const FILE_SHARE_READ: u32 = 1;
const CAUSE: &str = "the file may be open in another program";

#[test]
fn an_output_that_another_program_holds_open_names_that_cause() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", "a,b\n1,2\n");
    write_file(dir.path(), "b.csv", "a,b\n1,2\n");
    let held = write_file(dir.path(), "a.json", "old\n");
    let holder = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(FILE_SHARE_READ)
        .open(&held)
        .unwrap();
    for args in [
        &["a.csv"][..],
        &["a.csv", "--json"],
        &["a.csv", "b.csv"],
        &["a.csv", "b.csv", "--json"],
    ] {
        let output = iqleb()
            .current_dir(dir.path())
            .args(["convert", "--to", "json", "--overwrite"])
            .args(args)
            .output()
            .unwrap();
        let text = format!("{}{}", stderr_of(&output), stdout_of(&output));
        assert_eq!(output.status.code(), Some(1), "{args:?}: {text}");
        assert!(text.contains(CAUSE), "{args:?}: {text}");
    }
    drop(holder);
    assert_eq!(std::fs::read_to_string(&held).unwrap(), "old\n");
}
