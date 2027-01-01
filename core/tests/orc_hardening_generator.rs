use crate::common::error_fields::tag;
use crate::orc_hardening_support::{convert_to_text, staged};
use iqleb_core::OutputFormat;
use std::path::Path;
use std::process::{Command, Stdio};

const KINDS: [(&str, &str); 3] = [
    ("unspecified", "decimals-unspecified"),
    ("rle-v2", "rle-v2"),
    ("dst-zones", "zones"),
];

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

fn generate(python: &str, kind: &str, dir: &Path) {
    let script =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../scripts/orc-fixtures/generate_hardening.py");
    let output = Command::new(python)
        .arg("-I")
        .arg(script)
        .arg(kind)
        .arg("--out")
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

fn encoded_width(code: u8) -> u32 {
    const WIDE: [u32; 8] = [26, 28, 30, 32, 40, 48, 56, 64];
    match code {
        0..=23 => u32::from(code) + 1,
        _ => WIDE[usize::from(code) - 24],
    }
}

fn assert_header_declares_the_width_in_the_name(dir: &Path, name: &str) {
    let (kind, bits) = name
        .trim_end_matches(".orc")
        .trim_start_matches("rle_v2_")
        .split_once("_width_")
        .unwrap();
    let base = std::fs::read(dir.join(format!("rle_v2_{kind}.orc"))).unwrap();
    let damaged = std::fs::read(dir.join(name)).unwrap();
    assert_eq!(base.len(), damaged.len(), "{name}");
    let differing: Vec<_> = (0..base.len()).filter(|&i| base[i] != damaged[i]).collect();
    assert_eq!(differing.len(), 1, "{name}");
    let header = damaged[differing[0]];
    assert_eq!(header >> 6, 0b10, "{name}");
    assert_eq!(
        encoded_width((header >> 1) & 0x1f),
        bits.parse::<u32>().unwrap(),
        "{name}"
    );
}

fn outcome(orc: &Path) -> String {
    match convert_to_text(orc, OutputFormat::Csv) {
        Ok(csv) => csv,
        Err(error) => tag(&error).unwrap_or_else(|| error.kind().to_string()),
    }
}

#[test]
fn regenerated_fixtures_read_as_the_committed_ones_do() {
    let Some(python) = python() else {
        eprintln!("skipped: pyarrow and pyorc are not importable; install them or set IQLEB_ORC_PYTHON to a Python that has both");
        return;
    };
    let mut compared = 0;
    for (kind, folder) in KINDS {
        let dir = tempfile::tempdir().unwrap();
        generate(&python, kind, dir.path());
        let committed_dir = tempfile::tempdir().unwrap();
        let mut names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        for name in names {
            let regenerated = dir.path().join(&name);
            if name.contains("_width_") {
                assert_header_declares_the_width_in_the_name(dir.path(), &name);
            }
            if name.ends_with(".orc") {
                let committed = staged(folder, &name, committed_dir.path());
                assert_eq!(
                    outcome(&regenerated),
                    outcome(&committed),
                    "{folder}/{name}"
                );
            } else {
                let committed = crate::orc_hardening_support::read_fixture(folder, &name);
                assert_eq!(
                    std::fs::read_to_string(&regenerated).unwrap(),
                    committed,
                    "{folder}/{name}"
                );
            }
            compared += 1;
        }
    }
    assert_eq!(compared, 8 + 9 + 6);
}
