use crate::orc_support_files::disagreements;
use std::path::Path;
use std::process::{Command, Stdio};

fn python() -> Option<String> {
    let candidate = std::env::var("IQLEB_ORC_PYTHON").unwrap_or_else(|_| "python3".to_string());
    let usable = Command::new(&candidate)
        .args(["-I", "-c", "import pyarrow.orc, pyorc"])
        .stdin(Stdio::null())
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false);
    usable.then_some(candidate)
}

fn generate(python: &str, kind: &str, count: usize, dir: &Path) {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../scripts/orc-fixtures/generate.py");
    let seed = std::env::var("IQLEB_ORC_SEED").unwrap_or_else(|_| "2869".to_string());
    let output = Command::new(python)
        .args(["-I"])
        .arg(script)
        .arg(kind)
        .args(["--seed", &seed, "--count", &count.to_string(), "--out"])
        .arg(dir)
        .stdin(Stdio::null())
        .output()
        .expect("run the ORC fixture generator");
    assert!(
        output.status.success(),
        "generator failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn count() -> usize {
    std::env::var("IQLEB_ORC_COUNT")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(300)
}

#[test]
fn random_timestamp_columns_written_by_pyarrow_and_pyorc_round_trip() {
    let Some(python) = python() else {
        eprintln!("skipped: pyarrow and pyorc are not importable; install them or set IQLEB_ORC_PYTHON to a Python that has both");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    generate(&python, "timestamps", count(), dir.path());
    let (checked, wrong) = disagreements(dir.path(), "ts_");
    assert_eq!(checked, count());
    assert!(
        wrong.is_empty(),
        "{} of {checked} columns differ from pyarrow: {:?}",
        wrong.len(),
        &wrong[..wrong.len().min(10)]
    );
}

#[test]
fn random_decimal_columns_written_by_pyorc_round_trip() {
    let Some(python) = python() else {
        eprintln!("skipped: pyarrow and pyorc are not importable; install them or set IQLEB_ORC_PYTHON to a Python that has both");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    generate(&python, "decimals", count(), dir.path());
    let (checked, wrong) = disagreements(dir.path(), "dec_");
    assert_eq!(checked, count());
    assert!(
        wrong.is_empty(),
        "{} of {checked} columns differ from pyorc: {:?}",
        wrong.len(),
        &wrong[..wrong.len().min(10)]
    );
}
