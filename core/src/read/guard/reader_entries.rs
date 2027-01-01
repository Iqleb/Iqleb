use std::io::{Cursor, Read};
use std::path::Path;
use std::process::{Command, Stdio};

use ::zip::ZipArchive;

use super::*;

const SEED: &str = "7671";
const PACKAGES: usize = 18;

fn uv_available() -> bool {
    Command::new("uv")
        .arg("--version")
        .stdin(Stdio::null())
        .output()
        .is_ok_and(|output| output.status.success())
}

fn generate(dir: &Path) {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tools/mockdata");
    let output = Command::new("uv")
        .current_dir(project)
        .args(["run", "--locked", "python", "-B", "-m", "mockdata"])
        .args(["corpus", "zip-package", "--seed", SEED, "--count"])
        .arg(PACKAGES.to_string())
        .arg("--out")
        .arg(dir)
        .stdin(Stdio::null())
        .output()
        .expect("run the package generator");
    assert!(
        output.status.success(),
        "generator failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn opened_bytes(bytes: Vec<u8>) -> u64 {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
    (0..archive.len())
        .map(|index| {
            let mut content = Vec::new();
            archive
                .by_index(index)
                .unwrap()
                .read_to_end(&mut content)
                .unwrap();
            content.len() as u64
        })
        .sum()
}

#[test]
fn the_guard_measures_what_the_reader_opens_in_every_seeded_package() {
    if !uv_available() {
        eprintln!("skipped: uv is not available to run the mockdata generator");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    generate(dir.path());
    let mut disagreements = Vec::new();
    let mut checked = 0;
    for entry in std::fs::read_dir(dir.path()).unwrap() {
        let path = entry.unwrap().path();
        let opened = opened_bytes(std::fs::read(&path).unwrap());
        let refused_at_the_total = check_zip_expansion(&path, opened).is_err();
        let passed_under_the_total = check_zip_expansion(&path, opened - 1).is_ok();
        if refused_at_the_total || passed_under_the_total {
            disagreements.push((
                path.file_name().unwrap().to_owned(),
                refused_at_the_total,
                passed_under_the_total,
            ));
        }
        checked += 1;
    }
    assert_eq!(checked, PACKAGES);
    disagreements.sort();
    assert!(disagreements.is_empty(), "{disagreements:?}");
}
