use crate::common::{iqleb, run_on_two, stderr_of, write_file};

const PRICES: &[u8] = b"id    name price\n1     Ada     3.50\n22    Bo     10.00\n";

fn convert(dir: &std::path::Path, name: &str, extra: &[&str]) -> std::process::Output {
    let input = write_file(dir, name, PRICES);
    iqleb()
        .args([
            "convert",
            "--to",
            "delimited-text",
            "--fixed-widths",
            "6,5,8",
            "-o",
        ])
        .arg(dir.join("out.txt"))
        .args(extra)
        .arg(input)
        .output()
        .unwrap()
}

#[test]
fn a_fwf_and_a_dat_file_convert_to_delimited_text() {
    for name in ["prices.fwf", "prices.dat"] {
        let dir = tempfile::tempdir().unwrap();
        let output = convert(dir.path(), name, &[]);
        assert!(output.status.success(), "{name}: {}", stderr_of(&output));
        assert_eq!(
            std::fs::read_to_string(dir.path().join("out.txt")).unwrap(),
            "id,name,price\n1,Ada,3.50\n22,Bo,10.00\n"
        );
    }
}

#[test]
fn a_fwf_file_plans_delimited_text() {
    let dir = tempfile::tempdir().unwrap();
    let output = convert(dir.path(), "prices.fwf", &["--dry-run"]);
    assert!(output.status.success(), "{}", stderr_of(&output));
}

#[test]
fn a_fixed_width_txt_file_is_refused_delimited_text() {
    let dir = tempfile::tempdir().unwrap();
    let output = convert(dir.path(), "prices.txt", &[]);
    assert!(!output.status.success());
    assert!(
        stderr_of(&output).contains("already in that format"),
        "{}",
        stderr_of(&output)
    );
}

#[test]
fn a_fwf_file_converts_into_a_new_output_folder() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "prices.fwf", PRICES);
    let folder = dir.path().join("made");
    let output = run_on_two(
        &[
            "convert",
            "--to",
            "delimited-text",
            "--fixed-widths",
            "6,5,8",
            "--output-dir",
        ],
        &folder,
        input,
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(folder.join("prices.txt").is_file());
}
