use std::fs;
use std::process::{Command, Stdio};

use iqleb_formats::{allowed_outputs, menu_label_for, InputFormat};

fn control_docx_row() -> String {
    let dir = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["gen-sample-images", "--out-dir"])
        .arg(dir.path())
        .stdin(Stdio::null())
        .output()
        .expect("run xtask");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let manifest = fs::read_to_string(dir.path().join("MANIFEST.md")).unwrap();
    manifest
        .lines()
        .find(|line| line.starts_with("| `control.docx` |"))
        .expect("MANIFEST.md has a control.docx row")
        .to_owned()
}

#[test]
fn control_docx_row_lists_the_docx_menu_targets() {
    let row = control_docx_row();
    let targets = allowed_outputs(InputFormat::Docx);
    assert!(!targets.is_empty());
    for &output in targets {
        let label = menu_label_for(&[InputFormat::Docx], output);
        assert!(row.contains(&*label), "{row} does not name {label}");
    }
    assert!(!row.contains("must *not* appear"), "{row}");
}
