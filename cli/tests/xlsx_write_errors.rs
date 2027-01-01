#![cfg(target_os = "linux")]

use std::process::{Command, Output, Stdio};

use crate::common::{iqleb, run_in, stderr_of, write_file};

fn rows(count: usize) -> String {
    let mut csv = String::from("id,name\n");
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    for id in 0..count {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        csv.push_str(&format!("{id},{state}\n"));
    }
    csv
}

struct SmallDisk(std::path::PathBuf);

impl SmallDisk {
    fn mount(path: &std::path::Path) -> Option<Self> {
        std::fs::create_dir(path).unwrap();
        let mounted = Command::new("mount")
            .args(["-t", "tmpfs", "-o", "size=64k", "tmpfs"])
            .arg(path)
            .stdin(Stdio::null())
            .status()
            .is_ok_and(|status| status.success());
        mounted.then(|| SmallDisk(path.to_path_buf()))
    }
}

impl Drop for SmallDisk {
    fn drop(&mut self) {
        let _ = Command::new("umount")
            .arg(&self.0)
            .stdin(Stdio::null())
            .status();
    }
}

fn convert_onto(dir: &std::path::Path, disk: &std::path::Path, to: &str) -> Output {
    iqleb()
        .current_dir(dir)
        .args(["convert", "in.csv", "--to", to, "-o"])
        .arg(disk.join(format!("out.{to}")))
        .output()
        .unwrap()
}

#[test]
fn a_full_disk_fails_xlsx_with_the_same_wording_as_the_other_writers() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "in.csv", rows(20_000));
    let Some(disk) = SmallDisk::mount(&dir.path().join("mnt")) else {
        return;
    };
    let xlsx = stderr_of(&convert_onto(dir.path(), &disk.0, "xlsx"));
    let jsonl = stderr_of(&convert_onto(dir.path(), &disk.0, "jsonl"));
    let tsv = stderr_of(&convert_onto(dir.path(), &disk.0, "tsv"));
    let cause = "No space left on device (os error 28)\n";
    assert!(xlsx.starts_with("Failed while writing '"), "{xlsx}");
    assert!(xlsx.ends_with(&format!("out.xlsx': {cause}")), "{xlsx}");
    assert!(jsonl.ends_with(&format!("out.jsonl': {cause}")), "{jsonl}");
    assert!(tsv.ends_with(&format!("out.tsv': {cause}")), "{tsv}");
    assert_eq!(std::fs::read_dir(&disk.0).unwrap().count(), 0);
}

#[test]
fn a_long_column_name_keeps_json_output_bounded() {
    let dir = tempfile::tempdir().unwrap();
    write_file(
        dir.path(),
        "in.csv",
        format!("{}\n1\n", "h".repeat(1 << 20)),
    );
    let output = run_in(dir.path(), &["convert", "in.csv", "--to", "xlsx", "--json"]);
    assert!(output.stdout.len() < 2_000, "{}", output.stdout.len());
    assert!(output.stderr.len() < 1_000, "{}", output.stderr.len());
}

#[test]
fn standard_output_on_a_full_device_names_the_cause_without_a_library_prefix() {
    let dir = tempfile::tempdir().unwrap();
    let padded = (0..3_000).fold(String::from("id,name\n"), |csv, id| {
        csv + &format!("{id},\" {id} \"\n")
    });
    write_file(dir.path(), "in.csv", padded);
    let full = std::fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .unwrap();
    let output = iqleb()
        .current_dir(dir.path())
        .args(["convert", "in.csv", "--to", "tsv", "-o", "-"])
        .stdout(full)
        .output()
        .unwrap();
    assert_eq!(
        stderr_of(&output),
        "Failed while writing 'standard output': No space left on device (os error 28)\n"
    );
}
