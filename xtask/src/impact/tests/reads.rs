use std::path::Path;

use super::super::map::Read;
use super::super::strace::{inside, observed};

const LOG: &str = r#"1 execve("/repo/target/debug/t", ["t"], 0x7) = 0
1 openat(AT_FDCWD, "../data/a.csv", O_RDONLY|O_CLOEXEC) = 3
1 openat(AT_FDCWD, "/repo/core/tests", O_RDONLY|O_DIRECTORY) = 4
1 statx(AT_FDCWD, "tests/none", 0, STATX_ALL, 0x7) = -1 ENOENT (No such file or directory)
1 openat(AT_FDCWD, "/repo/target/debug/x", O_RDONLY) = 5
1 openat(AT_FDCWD, "/etc/passwd", O_RDONLY) = 5
2 execve("/usr/bin/git", ["git"], 0x7) = -1 ENOENT (No such file or directory)
2 execve("/repo/target/debug/iqleb", ["iqleb"], 0x7) = 0
"#;

#[test]
fn reads_listings_and_missing_files_of_the_repository_are_kept() {
    let seen = observed(LOG, Path::new("/repo"), Path::new("/repo/core"));
    let expected = [
        Read::File("data/a.csv".to_string()),
        Read::Listing("core/tests".to_string()),
        Read::Missing("core/tests/none".to_string()),
    ];
    assert_eq!(seen.reads, expected.into());
    assert_eq!(seen.own_programs, 2);
    assert!(!seen.runs_a_tool);
}

#[test]
fn a_start_that_the_log_splits_counts_as_a_start() {
    let log = LOG.replace(
        "= -1 ENOENT (No such file or directory)\n2",
        "<unfinished ...>\n2",
    );
    let seen = observed(&log, Path::new("/repo"), Path::new("/repo/core"));
    assert!(seen.runs_a_tool);
}

#[test]
fn a_started_tool_that_reads_the_repository_is_noticed() {
    let log = LOG.replace("-1 ENOENT (No such file or directory)\n2", "0\n2");
    let seen = observed(&log, Path::new("/repo"), Path::new("/repo/core"));
    assert!(seen.runs_a_tool);
}

#[test]
fn a_source_file_mounted_from_another_crate_keeps_its_own_path() {
    let of = |path| inside(Path::new(path), Path::new("/repo"));
    let mounted = of("/repo/cli/tests/../../iqleb-image/tests/tool.rs");
    assert_eq!(mounted.as_deref(), Some("iqleb-image/tests/tool.rs"));
    assert_eq!(of("/repo/target/debug/build/x/out/made.rs"), None);
}
