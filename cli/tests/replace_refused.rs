use crate::common;

use common::{iqleb, listing as names, write_file};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const CAUSE: &str = "The existing file can't be replaced";
const REMEDY: &str = "Choose another output name or folder (-o or --output-dir on the command line), or remove the file, then try again.";

fn other_user() -> Option<Command> {
    let mut command = Command::new("setpriv");
    command
        .args(["--reuid=65534", "--regid=65534", "--clear-groups"])
        .arg(env!("CARGO_BIN_EXE_iqleb"))
        .arg("--version");
    let works = command
        .stdin(Stdio::null())
        .output()
        .is_ok_and(|output| output.status.success());
    works.then(|| {
        let mut command = Command::new("setpriv");
        command
            .args(["--reuid=65534", "--regid=65534", "--clear-groups"])
            .arg(env!("CARGO_BIN_EXE_iqleb"));
        command
    })
}

fn sticky_folder() -> (tempfile::TempDir, std::path::PathBuf) {
    let root = tempfile::tempdir().unwrap();
    std::fs::set_permissions(root.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
    let folder = root.path().join("sticky");
    std::fs::create_dir(&folder).unwrap();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o1777)).unwrap();
    let input = write_file(&folder, "in.csv", "a,b\n1,2\n");
    std::fs::set_permissions(&input, std::fs::Permissions::from_mode(0o644)).unwrap();
    (root, folder)
}

fn run(mut command: Command, args: &[&str], folder: &Path) -> Output {
    command
        .current_dir(folder)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

#[test]
fn another_users_file_in_a_sticky_folder_names_cause_and_remedy() {
    if current_uid() != 0 || other_user().is_none() {
        return;
    }
    let (_root, folder) = sticky_folder();
    let out = write_file(&folder, "out.json", "old\n");
    std::fs::set_permissions(&out, std::fs::Permissions::from_mode(0o666)).unwrap();
    let args = [
        "convert",
        "in.csv",
        "--to",
        "json",
        "-o",
        "out.json",
        "--overwrite",
    ];

    let text = run(other_user().unwrap(), &args, &folder);
    let stderr = String::from_utf8_lossy(&text.stderr);
    assert_eq!(text.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains(CAUSE), "{stderr}");
    assert!(stderr.contains(REMEDY), "{stderr}");

    let json = run(
        other_user().unwrap(),
        &[&args[..], &["--json"]].concat(),
        &folder,
    );
    let summary: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    let result = &summary["results"][0];
    assert_eq!(result["errorKind"], "write-failed", "{summary}");
    let message = result["error"].as_str().unwrap();
    assert!(
        message.contains(CAUSE) && message.contains(REMEDY),
        "{message}"
    );

    assert_eq!(std::fs::read_to_string(&out).unwrap(), "old\n");
    assert_eq!(names(&folder), ["in.csv", "out.json"]);
}

#[test]
fn an_immutable_file_names_cause_and_remedy_and_other_files_still_convert() {
    if current_uid() != 0 {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let imm = write_file(dir.path(), "imm.json", "old\n");
    let locked = Command::new("chattr")
        .arg("+i")
        .arg(&imm)
        .stdin(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if !locked {
        return;
    }
    let unlock = Unlock(imm.clone());
    write_file(dir.path(), "imm.csv", "a,b\n1,2\n");
    write_file(dir.path(), "ok.csv", "a,b\n3,4\n");

    let single = run(
        iqleb(),
        &[
            "convert",
            "imm.csv",
            "--to",
            "json",
            "-o",
            "imm.json",
            "--overwrite",
        ],
        dir.path(),
    );
    let stderr = String::from_utf8_lossy(&single.stderr);
    assert_eq!(single.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains(CAUSE) && stderr.contains(REMEDY),
        "{stderr}"
    );

    let skipped = run(
        iqleb(),
        &[
            "convert",
            "imm.csv",
            "--to",
            "json",
            "-o",
            "imm.json",
            "--skip-existing",
        ],
        dir.path(),
    );
    assert_eq!(skipped.status.code(), Some(0));

    let batch = run(
        iqleb(),
        &[
            "convert",
            "imm.csv",
            "ok.csv",
            "--to",
            "json",
            "--jobs",
            "4",
            "--overwrite",
        ],
        dir.path(),
    );
    let stderr = String::from_utf8_lossy(&batch.stderr);
    assert_eq!(batch.status.code(), Some(1), "{stderr}");
    let converted: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.path().join("ok.json")).unwrap()).unwrap();
    assert_eq!(converted, serde_json::json!([{"a": 3, "b": 4}]));
    assert_eq!(std::fs::read_to_string(&imm).unwrap(), "old\n");
    drop(unlock);
    assert_eq!(
        names(dir.path()),
        ["imm.csv", "imm.json", "ok.csv", "ok.json"]
    );
}

struct Unlock(std::path::PathBuf);

impl Drop for Unlock {
    fn drop(&mut self) {
        let _ = Command::new("chattr").arg("-i").arg(&self.0).status();
    }
}

fn current_uid() -> u32 {
    std::fs::metadata("/proc/self")
        .map(|metadata| std::os::unix::fs::MetadataExt::uid(&metadata))
        .unwrap_or(1)
}
