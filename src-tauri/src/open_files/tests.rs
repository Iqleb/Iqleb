use std::process::Command;

use super::*;
use crate::test_exec::LockedSpawn;

const CHILD: &str = "IQLEB_OPEN_FILES_CHILD";
const TEST: &str = "open_files::tests::the_limit_a_mac_app_starts_with_is_raised_for_folder_runs";

#[test]
fn the_limit_a_mac_app_starts_with_is_raised_for_folder_runs() {
    if std::env::var_os(CHILD).is_some() {
        assert_eq!(soft_limit(), Some(256));
        raise_limit();
        let limit = current().unwrap();
        assert_eq!(limit.soft, limit.hard.min(CEILING));
        return;
    }
    let output = Command::new("sh")
        .args(["-c", "ulimit -Sn 256 && exec \"$0\" \"$@\""])
        .arg(std::env::current_exe().unwrap())
        .args(["--exact", TEST])
        .env(CHILD, "1")
        .locked_output()
        .unwrap();
    let report = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && report.contains("1 passed"),
        "{report}"
    );
}
