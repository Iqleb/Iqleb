use crate::common;

use common::{iqleb, stderr_of, stdout_of, write_file};
use rust_xlsxwriter::Workbook;
use std::path::{Path, PathBuf};
use std::process::Output;

const CSV: &str = "a,b\n1,2\n3,4\n";
const SEMICOLON: &str = "a;b;c\n1;2;3\n4;5;6\n";
const DELAY: &str = "IQLEB_BATCH_TEST_DELAY_MS";

fn files(dir: &Path, count: usize, content: &str) -> Vec<PathBuf> {
    (0..count)
        .map(|index| write_file(dir, &format!("f{index}.csv"), content))
        .collect()
}

fn run(inputs: &[PathBuf], jobs: &str, delay: &str) -> Output {
    iqleb()
        .args(["convert", "--overwrite", "-j", jobs])
        .env(DELAY, delay)
        .args(inputs)
        .output()
        .expect("run iqleb")
}

fn result_names(stdout: &str) -> Vec<String> {
    stdout
        .lines()
        .filter_map(|line| line.split_once(" → "))
        .map(|(input, _)| input.rsplit(['/', '\\']).next().unwrap().to_owned())
        .collect()
}

#[test]
fn result_lines_follow_input_order_when_early_jobs_finish_last() {
    let dir = tempfile::tempdir().unwrap();
    let inputs = files(dir.path(), 6, CSV);

    let output = run(&inputs, "4", "0:900,1:500");

    assert!(output.status.success(), "{}", stderr_of(&output));
    let stdout = stdout_of(&output);
    let expected: Vec<String> = (0..6).map(|index| format!("f{index}.csv")).collect();
    assert_eq!(result_names(&stdout), expected, "{stdout}");
    assert!(stdout.trim_end().ends_with("6 files converted"), "{stdout}");
}

#[test]
fn the_log_is_identical_for_one_job_and_for_many() {
    let dir = tempfile::tempdir().unwrap();
    let mut inputs = files(dir.path(), 5, SEMICOLON);
    inputs.insert(2, write_file(dir.path(), "bad.foo", "not a data file"));

    let serial = run(&inputs, "1", "");
    let parallel = run(&inputs, "4", "0:700,1:300,3:100");

    assert_eq!(
        stdout_of(&serial),
        stdout_of(&parallel).replace(", replaced the existing file", "")
    );
    assert_eq!(stderr_of(&serial), stderr_of(&parallel));
}

#[test]
fn a_failing_input_appears_at_its_position_and_notes_stay_with_their_job() {
    let dir = tempfile::tempdir().unwrap();
    let mut inputs = files(dir.path(), 4, SEMICOLON);
    inputs.insert(2, write_file(dir.path(), "bad.foo", "not a data file"));

    let output = run(&inputs, "4", "0:800,1:400");

    let stderr = stderr_of(&output);
    let order: Vec<String> = stderr
        .lines()
        .filter_map(|line| {
            ["f0", "f1", "bad", "f2", "f3"]
                .into_iter()
                .find(|name| line.contains(&format!("{name}.")))
                .map(str::to_owned)
        })
        .collect();
    assert_eq!(order, ["f0", "f1", "bad", "f2", "f3"], "{stderr}");
    assert!(
        stderr.trim_end().ends_with("1 of 5 conversions failed."),
        "{stderr}"
    );
}

#[test]
fn sheet_fan_out_lines_follow_the_planned_order() {
    let dir = tempfile::tempdir().unwrap();
    let book = dir.path().join("book.xlsx");
    let mut workbook = Workbook::new();
    for index in 0..6 {
        let sheet = workbook
            .add_worksheet()
            .set_name(format!("s{index}"))
            .unwrap();
        sheet.write_string(0, 0, "a").unwrap();
        sheet.write_number(1, 0, index as f64).unwrap();
    }
    workbook.save(&book).unwrap();

    let output = iqleb()
        .args(["convert", "--overwrite", "--sheet", "all", "-j", "4"])
        .env(DELAY, "0:900,1:500")
        .arg(&book)
        .output()
        .expect("run iqleb");

    assert!(output.status.success(), "{}", stderr_of(&output));
    let stdout = stdout_of(&output);
    let positions: Vec<usize> = (0..6)
        .map(|index| stdout.find(&format!("book-s{index}.parquet")).unwrap())
        .collect();
    assert!(
        positions.windows(2).all(|pair| pair[0] < pair[1]),
        "{stdout}"
    );
}

#[cfg(unix)]
#[test]
fn an_interrupt_prints_the_completed_jobs_in_input_order_before_the_cancellation() {
    let dir = tempfile::tempdir().unwrap();
    let inputs = files(dir.path(), 4, CSV);
    let child = iqleb()
        .args(["convert", "--overwrite", "-j", "4"])
        .env(DELAY, "1:4000")
        .args(&inputs)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("spawn iqleb");
    std::thread::sleep(std::time::Duration::from_millis(1500));
    let kill = std::process::Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(kill.success());

    let output = child.wait_with_output().unwrap();

    assert_eq!(output.status.code(), Some(130), "{}", stderr_of(&output));
    let stdout = stdout_of(&output);
    assert_eq!(
        result_names(&stdout),
        ["f0.csv", "f2.csv", "f3.csv"],
        "{stdout}"
    );
    assert!(stderr_of(&output).contains("Cancelled after"));
}
