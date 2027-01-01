use crate::common::{run_on, stderr_of, stdout_of, write_file};

#[test]
fn a_parquet_output_larger_than_its_input_is_not_reported_as_smaller() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "two.csv", "id,name\n1,a\n2,b\n");

    let output = run_on(&["convert", "--to", "parquet"], &input);

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let stdout = stdout_of(&output);
    assert!(!stdout.contains("smaller"), "stdout: {stdout}");
    assert!(stdout.contains("16 B → "), "stdout: {stdout}");
}

#[test]
fn a_parquet_output_smaller_than_its_input_reports_the_ratio() {
    let dir = tempfile::tempdir().unwrap();
    let mut csv = String::from("id,name\n");
    for _ in 0..5000 {
        csv.push_str("1,repeated value\n");
    }
    let input = write_file(dir.path(), "big.csv", &csv);

    let output = run_on(&["convert", "--to", "parquet"], &input);

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert!(stdout_of(&output).contains("× smaller)"));
}

fn incompressible_csv(rows: u32) -> String {
    let mut state = 1u32;
    let mut csv = String::from("a\n");
    for _ in 0..rows {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        csv.push_str(&format!("{state:08x}\n"));
    }
    csv
}

#[test]
fn a_smaller_parquet_output_reports_binary_unit_names() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "big.csv", "1,repeated value\n".repeat(200_000));

    let output = run_on(&["convert", "--to", "parquet"], &input);

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let stdout = stdout_of(&output);
    assert!(
        stdout.contains("3.2 MiB → ") && stdout.contains(" KiB (") && stdout.contains("× smaller)"),
        "stdout: {stdout}"
    );
    assert!(
        !stdout.contains(" KB") && !stdout.contains(" MB"),
        "stdout: {stdout}"
    );
}

#[test]
fn a_larger_parquet_output_reports_binary_unit_names() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "random.csv", incompressible_csv(150));

    let output = run_on(&["convert", "--to", "parquet"], &input);

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let stdout = stdout_of(&output);
    assert!(stdout.contains("1.3 KiB → 2.1 KiB"), "stdout: {stdout}");
}
