use std::io;
use std::path::Path;

use super::*;
use crate::test_exec::{spawning, write_executable, LockedSpawn};

fn held_opener(dir: &Path) -> PathBuf {
    let stub = dir.join("xdg-open-held");
    write_executable(
        &stub,
        "#!/bin/sh\ni=0; while [ ! -e \"$(dirname \"$0\")/release\" ] && [ $i -lt 400 ]; do i=$((i+1)); sleep 0.05; done\n",
    );
    stub
}

#[test]
fn a_refused_reaper_thread_still_reports_the_launched_opener_as_success() {
    let dir = tempfile::tempdir().unwrap();
    let stub = held_opener(dir.path());

    let result = spawning(|| {
        run_opener_with(stub.as_os_str(), dir.path(), no_application, |_child| {
            Err(io::Error::from(io::ErrorKind::WouldBlock))
        })
    });

    std::fs::write(dir.path().join("release"), "").unwrap();
    assert!(result.is_ok());
}

#[test]
fn the_real_reaper_starts_a_thread_that_waits_for_the_child() {
    let child = Command::new("true").locked_spawn().unwrap();

    assert!(start_reaper(child).is_ok());
}
