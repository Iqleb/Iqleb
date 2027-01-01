use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::disk::*;
use super::tests::argument_parsing::defaults;
use super::*;

const GIB_KIB: u64 = 1 << 20;

fn free(gib: u64) -> Free {
    Free {
        kib: gib * GIB_KIB,
        mount: "/".to_string(),
    }
}

fn plan(flags: [bool; 6]) -> Plan {
    Plan {
        test_skipped: flags[0],
        workspace_test: flags[1],
        clippy: flags[2],
        clippy_features: flags[3],
        fuzzing_build: flags[4],
        other_platform: flags[5],
    }
}

fn options(skip: &[&str]) -> Options {
    Options {
        skip: skip.iter().map(|s| s.to_string()).collect(),
        ..defaults()
    }
}

fn diff(paths: &[&str]) -> Result<Vec<String>, String> {
    Ok(paths.iter().map(|p| p.to_string()).collect())
}

#[test]
fn refusal_is_the_issue_message_with_the_floor_and_the_free_gib() {
    let reason = decide(Need::Cold, Some(&free(9)), None).unwrap_err();
    assert_eq!(
        reason,
        "free disk 9 GiB is below 10 GiB: run cargo xtask clean --agent, then export CARGO_INCREMENTAL=0 (docs/contributing/workflow.md#low-disk)"
    );
    assert!(decide(Need::Cold, Some(&free(11)), None).is_ok());
}

#[test]
fn floors_are_ten_gib_for_cold_builds_and_seven_for_light_ones() {
    assert_eq!(Need::Cold.floor_gib(), 10);
    assert_eq!(Need::Light.floor_gib(), 7);
    assert_eq!(Need::None.floor_gib(), 0);
    assert!(decide(Need::Cold, Some(&free(10)), None).is_ok());
    assert!(decide(Need::Light, Some(&free(7)), None).is_ok());
    assert!(decide(Need::Light, Some(&free(6)), None).is_err());
    let almost = Free {
        kib: 10 * GIB_KIB - 1,
        mount: "/".to_string(),
    };
    assert!(decide(Need::Cold, Some(&almost), None).is_err());
}

#[test]
fn no_cargo_stage_and_unknown_free_space_never_refuse() {
    assert!(decide(Need::None, Some(&free(0)), None).is_ok());
    assert!(decide(Need::None, Some(&free(0)), Some("999")).is_ok());
    assert!(decide(Need::Cold, None, None).is_ok());
}

#[test]
fn override_replaces_the_floor_and_zero_disables() {
    assert!(decide(Need::Light, Some(&free(50)), Some("100")).is_err());
    assert!(decide(Need::Cold, Some(&free(5)), Some("4")).is_ok());
    assert!(decide(Need::Cold, Some(&free(0)), Some("0")).is_ok());
    assert!(decide(Need::Cold, Some(&free(1)), Some(" ")).is_err());
    assert!(decide(Need::Cold, Some(&free(11)), Some(" ")).is_ok());
    assert!(decide(Need::Cold, Some(&free(11)), Some("")).is_ok());
    for bad in ["ten", "-1", "1e3", "0x10"] {
        let reason = decide(Need::Cold, Some(&free(50)), Some(bad)).unwrap_err();
        assert!(reason.contains(MIN_FREE_ENV), "{bad}: {reason}");
    }
}

#[test]
fn need_follows_the_planned_stages() {
    for (flags, need) in [
        ([false, true, true, true, true, true], Need::Cold),
        ([true, false, false, true, false, false], Need::Cold),
        ([true, false, false, false, true, false], Need::Cold),
        ([true, false, true, false, false, false], Need::Light),
        ([true, false, false, false, false, true], Need::Light),
        ([false, false, false, false, false, false], Need::Light),
        ([true, false, false, false, false, false], Need::None),
    ] {
        assert_eq!(plan(flags).need(), need, "{flags:?}");
    }
}

#[test]
fn test_stage_need_is_cold_for_the_workspace_light_for_xtask_and_none_when_skipped() {
    for (flags, need) in [
        ([false, true, false, false, false, false], Need::Cold),
        ([false, false, false, false, false, false], Need::Light),
        ([true, true, true, true, true, true], Need::None),
    ] {
        assert_eq!(plan(flags).test_need(), need, "{flags:?}");
    }
}

#[test]
fn plan_honours_skip_test_and_the_diff_skips() {
    let code = diff(&["core/src/lib.rs"]);
    let skipped = plan_for(&options(&["test"]), &code);
    assert!(skipped.test_skipped && !skipped.workspace_test);
    let ran = plan_for(&options(&[]), &code);
    assert!(!ran.test_skipped && ran.workspace_test);
    let docs = plan_for(&options(&[]), &diff(&["docs/ci.md"]));
    assert!(!docs.workspace_test && !docs.clippy_features && !docs.fuzzing_build);
    assert_eq!(docs.need(), Need::Light);
    let none = plan_for(
        &options(&["test", "clippy", "other-platform"]),
        &diff(&["docs/ci.md"]),
    );
    assert_eq!(none.need(), Need::None);
}

fn plan_for(options: &Options, diff: &Result<Vec<String>, String>) -> Plan {
    super::disk::plan(options, diff)
}

#[test]
fn df_columns_are_read_from_the_capacity_column() {
    let header = "Filesystem 1024-blocks Used Available Capacity Mounted on\n";
    let plain = format!("{header}/dev/vda 264241152 9764864 31457280 24% /\n");
    assert_eq!(
        parse_df(&plain),
        Some(Free {
            kib: 31457280,
            mount: "/".to_string()
        })
    );
    let spaced = format!("{header}//srv/my share 1000 200 800 20% /mnt/s\n");
    assert_eq!(
        parse_df(&spaced),
        Some(Free {
            kib: 800,
            mount: "/mnt/s".to_string()
        })
    );
    let auto = format!("{header}map auto_home 0 0 0 100% /System/Volumes/Data/home\n");
    assert_eq!(parse_df(&auto).unwrap().kib, 0);
    let mount_spaces = format!("{header}/dev/sdb1 100 40 60 40% /mnt/my disk\n");
    assert_eq!(parse_df(&mount_spaces).unwrap().mount, "/mnt/my disk");
}

#[test]
fn only_a_numeric_capacity_column_with_three_numeric_columns_before_it_counts() {
    let odd_name = "h\nx 1 2 3 y% 5 6 7 50% /m\n";
    assert_eq!(
        parse_df(odd_name),
        Some(Free {
            kib: 7,
            mount: "/m".to_string()
        })
    );
    assert_eq!(parse_df("h\nfs 5 6 50% /m\n"), None);
    assert_eq!(parse_df("h\nfs a 5 6 50% /m\n"), None);
}

#[test]
fn unparseable_df_output_is_unknown() {
    assert_eq!(parse_df(""), None);
    assert_eq!(parse_df("header only\n"), None);
    assert_eq!(parse_df("h\nfs 1 2 x 4% /\n"), None);
    assert_eq!(parse_df("h\nfs 1 2 3 4% \n"), None);
    assert_eq!(parse_df("h\nfs 1 2 3 4 /\n"), None);
}

#[test]
fn report_names_free_gib_and_mount_or_unknown() {
    let line = report(Some(&Free {
        kib: 5 * GIB_KIB,
        mount: "/data".to_string(),
    }));
    assert_eq!(line, "free disk: 5 GiB on /data");
    assert_eq!(report(None), "free disk: unknown");
}

#[test]
fn empty_cargo_target_dir_falls_back_to_target() {
    let root = Path::new("/repo");
    assert_eq!(target_dir_from(root, None), PathBuf::from("/repo/target"));
    assert_eq!(
        target_dir_from(root, Some(OsString::new())),
        PathBuf::from("/repo/target")
    );
    assert_eq!(
        target_dir_from(root, Some(OsString::from("out"))),
        PathBuf::from("/repo/out")
    );
}

#[test]
fn free_space_is_read_once_from_the_target_or_else_the_repository_root() {
    let root = tempfile::tempdir().unwrap();
    let target = root.path().join("target");
    let calls = std::cell::RefCell::new(Vec::new());
    let record = |path: &Path| {
        calls.borrow_mut().push(path.to_path_buf());
        None
    };
    assert_eq!(free_for(record, &target, root.path()), None);
    assert_eq!(*calls.borrow(), vec![root.path().to_path_buf()]);
    std::fs::create_dir(&target).unwrap();
    calls.borrow_mut().clear();
    assert_eq!(free_for(record, &target, root.path()), None);
    assert_eq!(*calls.borrow(), vec![target.clone()]);
    let answer = |path: &Path| Some(free(if path == target { 1 } else { 2 }));
    assert_eq!(free_for(answer, &target, root.path()), Some(free(1)));
}

#[test]
fn the_production_df_timeout_is_five_seconds_and_the_override_is_milliseconds() {
    assert_eq!(DF_TIMEOUT, Duration::from_secs(5));
    assert_eq!(df_timeout(None), DF_TIMEOUT);
    assert_eq!(df_timeout(Some("200")), Duration::from_millis(200));
    assert_eq!(df_timeout(Some(" 7 ")), Duration::from_millis(7));
    for bad in ["", "x", "-1", "1.5"] {
        assert_eq!(df_timeout(Some(bad)), DF_TIMEOUT, "{bad}");
    }
}

#[test]
fn the_recheck_is_skipped_when_the_first_probe_was_unknown() {
    let root = tempfile::tempdir().unwrap();
    assert!(check(root.path(), Need::Cold, false).is_ok());
}

#[cfg(unix)]
fn stub_df(dir: &Path, body: &str) -> PathBuf {
    let path = dir.join("df");
    crate::exec_ready::write_executable(
        &path,
        &format!("#!/bin/sh\n[ \"$1\" = --ready ] && exit 0\n{body}\n"),
    );
    path
}

#[cfg(unix)]
const STUB_OUTPUT: &str =
    "printf 'Filesystem 1024-blocks Used Available Capacity Mounted on\\n/dev/x 10 5 5 50%% /m\\n'";

#[cfg(unix)]
#[test]
fn a_hung_df_is_killed_and_reported_unknown() {
    let dir = tempfile::tempdir().unwrap();
    let pid_file = dir.path().join("pid");
    let stub = stub_df(
        dir.path(),
        &format!(
            "echo $$ > '{}'\nsleep 15\ntouch '{}'\n{STUB_OUTPUT}",
            pid_file.display(),
            dir.path().join("finished").display()
        ),
    );
    let got = probe_with(stub.as_os_str(), dir.path(), Duration::from_secs(5));
    assert_eq!(got, None);
    let pid = std::fs::read_to_string(&pid_file).unwrap();
    assert!(!Path::new("/proc").join(pid.trim()).exists());
    assert!(!dir.path().join("finished").exists());
}

#[cfg(unix)]
#[test]
fn df_is_asked_for_posix_output_in_kibibytes() {
    let dir = tempfile::tempdir().unwrap();
    let stub = stub_df(
        dir.path(),
        &format!("[ \"$1\" = \"-Pk\" ] || exit 1\n{STUB_OUTPUT}"),
    );
    let got = probe_with(stub.as_os_str(), dir.path(), Duration::from_secs(30));
    assert_eq!(
        got,
        Some(Free {
            kib: 5,
            mount: "/m".to_string()
        })
    );
    let plain = stub_df(dir.path(), "[ \"$1\" = \"-Pk\" ] && exit 1\necho garbage");
    assert_eq!(
        probe_with(plain.as_os_str(), dir.path(), Duration::from_secs(30)),
        None
    );
}

#[cfg(unix)]
#[test]
fn a_df_that_outlasts_the_deadline_is_killed_even_if_it_would_finish_before_the_next_poll() {
    let dir = tempfile::tempdir().unwrap();
    let stub = stub_df(dir.path(), &format!("sleep 2\n{STUB_OUTPUT}"));
    let got = probe_with(stub.as_os_str(), dir.path(), Duration::from_millis(300));
    assert_eq!(got, None);
}

#[test]
fn a_missing_df_is_unknown() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("no-such-df");
    assert_eq!(
        probe_with(missing.as_os_str(), dir.path(), Duration::from_secs(1)),
        None
    );
}
