use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::process::Command;

const FOLDER: &str = "IQLEB_TEST_GATE_FOLDER";

fn entries(dir: &Path) -> Vec<std::path::PathBuf> {
    std::fs::read_dir(dir)
        .map(|entries| entries.map(|entry| entry.unwrap().path()).collect())
        .unwrap_or_default()
}

fn mode(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().mode() & 0o777
}

#[test]
fn gate_state_child() {
    let Some(folder) = std::env::var_os(FOLDER) else {
        return;
    };
    let held = iqleb_core::lock_pending(Path::new(&folder));
    assert!(iqleb_core::SweepGate::enter(Path::new(&folder)).is_none());
    drop(held);
}

#[test]
fn folder_coordination_state_is_private_to_the_account() {
    let [state, temp, folder] = [(); 3].map(|()| tempfile::tempdir().unwrap());
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["gate_privacy::gate_state_child"])
        .env(FOLDER, folder.path())
        .env("XDG_STATE_HOME", state.path())
        .env("TMPDIR", temp.path())
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(entries(temp.path()), Vec::<std::path::PathBuf>::new());
    let gates = state.path().join("iqleb/gates");
    assert_eq!(mode(&gates), 0o700);
    let files = entries(&gates);
    assert_eq!(files.len(), 1);
    assert_eq!(mode(&files[0]), 0o600);
}
