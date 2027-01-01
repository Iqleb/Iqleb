#![cfg(target_os = "linux")]

use crate::common::{iqleb, listing, stderr_of};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output, Stdio};

fn open_directory(path: &Path) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o777)).unwrap();
}

fn running_as_root() -> bool {
    let output = Command::new("id").arg("-u").output().unwrap();
    String::from_utf8_lossy(&output.stdout).trim() == "0"
}

fn run_limited(dir: &Path, limit: u32, args: &[&str]) -> Output {
    run_limited_with(dir, limit, &[], args)
}

fn run_limited_with(dir: &Path, limit: u32, env: &[(&str, &str)], args: &[&str]) -> Output {
    run_limited_input(dir, limit, env, args, &[])
}

const TEXT_FILE_BUSY: i32 = 26;
const START_ATTEMPTS: u32 = 50;

fn run_limited_input(
    dir: &Path,
    limit: u32,
    env: &[(&str, &str)],
    args: &[&str],
    input: &[u8],
) -> Output {
    let binary = dir.join("iqleb-under-test");
    std::fs::copy(iqleb().get_program(), &binary).unwrap();
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut attempts = 1;
    loop {
        let result = start_limited(dir, &binary, limit, env, args, input);
        let busy = match &result {
            Ok(output) => {
                output.status.code() == Some(126)
                    && String::from_utf8_lossy(&output.stderr).contains("Text file busy")
            }
            Err(error) => error.raw_os_error() == Some(TEXT_FILE_BUSY),
        };
        if !busy || attempts == START_ATTEMPTS {
            return result.unwrap();
        }
        attempts += 1;
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

fn start_limited(
    dir: &Path,
    binary: &Path,
    limit: u32,
    env: &[(&str, &str)],
    args: &[&str],
    input: &[u8],
) -> std::io::Result<Output> {
    let mut command = if running_as_root() {
        let mut command = Command::new("setpriv");
        command.args(["--reuid=65534", "--regid=65534", "--clear-groups", "bash"]);
        command
    } else {
        Command::new("bash")
    };
    let mut child = command
        .args(["-c", "ulimit -u \"$0\" && exec \"$@\"", &limit.to_string()])
        .arg(binary)
        .args(args)
        .envs(env.iter().copied())
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut stdin = child.stdin.take().unwrap();
    let input = input.to_vec();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&input);
    });
    let output = child.wait_with_output();
    writer.join().unwrap();
    output
}

fn csv_rows(rows: usize) -> String {
    let mut text = String::from("a,b\n");
    for index in 0..rows {
        text.push_str(&format!("{index},{index}\n"));
    }
    text
}

fn assert_nothing_left(dir: &Path, input: &str) {
    let mut names = vec![input.to_owned(), "iqleb-under-test".to_owned()];
    names.sort();
    assert_eq!(listing(dir), names);
}

#[test]
fn a_text_file_that_cannot_start_a_worker_thread_converts_on_the_calling_thread() {
    let dir = tempfile::tempdir().unwrap();
    open_directory(dir.path());
    std::fs::write(dir.path().join("s.csv"), csv_rows(1000)).unwrap();
    for jobs in ["1", "4"] {
        let output = run_limited(
            dir.path(),
            1,
            &["convert", "s.csv", "--to", "parquet", "--jobs", jobs],
        );
        assert!(
            output.status.success(),
            "jobs {jobs}: {}",
            stderr_of(&output)
        );
        assert!(dir.path().join("s.parquet").exists(), "jobs {jobs}");
        std::fs::remove_file(dir.path().join("s.parquet")).unwrap();
    }
}

#[test]
fn an_unlimited_run_converts_the_same_file_the_same_way() {
    let dir = tempfile::tempdir().unwrap();
    open_directory(dir.path());
    std::fs::write(dir.path().join("s.csv"), csv_rows(1000)).unwrap();
    let output = run_limited(
        dir.path(),
        4096,
        &["convert", "s.csv", "--to", "parquet", "--jobs", "1"],
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    let limited = std::fs::read(dir.path().join("s.parquet")).unwrap();
    std::fs::remove_file(dir.path().join("s.parquet")).unwrap();
    let plain = iqleb()
        .args(["convert", "s.csv", "--to", "parquet", "--jobs", "1"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(plain.status.success(), "{}", stderr_of(&plain));
    assert_eq!(
        std::fs::read(dir.path().join("s.parquet")).unwrap(),
        limited
    );
}

#[test]
fn several_files_convert_under_a_limit_that_refuses_every_extra_thread() {
    let dir = tempfile::tempdir().unwrap();
    open_directory(dir.path());
    for name in ["a", "b", "c"] {
        std::fs::write(dir.path().join(format!("{name}.csv")), csv_rows(50)).unwrap();
    }
    for limit in [1, 2, 3] {
        let output = run_limited(
            dir.path(),
            limit,
            &[
                "convert", "a.csv", "b.csv", "c.csv", "--to", "parquet", "--jobs", "3",
            ],
        );
        assert!(
            output.status.success(),
            "limit {limit}: {}",
            stderr_of(&output)
        );
        for name in ["a", "b", "c"] {
            let parquet = dir.path().join(format!("{name}.parquet"));
            assert!(parquet.exists(), "limit {limit} {name}");
            std::fs::remove_file(parquet).unwrap();
        }
    }
}

#[test]
fn a_split_text_file_that_cannot_start_any_worker_converts_to_the_same_bytes() {
    let dir = tempfile::tempdir().unwrap();
    open_directory(dir.path());
    std::fs::write(dir.path().join("s.csv"), csv_rows(5000)).unwrap();
    assert_limited_matches_unlimited(
        dir.path(),
        &[("IQLEB_TEXT_PARALLEL_MIN_BYTES", "1")],
        &["convert", "s.csv", "--to", "jsonl", "--jobs", "4"],
        "s.jsonl",
    );
}

#[test]
fn a_split_text_file_under_a_limit_that_admits_some_workers_converts() {
    let dir = tempfile::tempdir().unwrap();
    open_directory(dir.path());
    std::fs::write(dir.path().join("s.csv"), csv_rows(5000)).unwrap();
    for limit in [2, 3, 4] {
        let output = run_limited_with(
            dir.path(),
            limit,
            &[("IQLEB_TEXT_PARALLEL_MIN_BYTES", "1")],
            &["convert", "s.csv", "--to", "jsonl", "--jobs", "4"],
        );
        assert!(
            output.status.success(),
            "limit {limit}: {}",
            stderr_of(&output)
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("s.jsonl"))
                .unwrap()
                .lines()
                .count(),
            5000,
            "limit {limit}"
        );
        std::fs::remove_file(dir.path().join("s.jsonl")).unwrap();
    }
}

fn sqlite_bytes() -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("source.db");
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute_batch("CREATE TABLE t(a INTEGER); INSERT INTO t VALUES (1), (2);")
        .unwrap();
    conn.close().unwrap();
    std::fs::read(&db).unwrap()
}

fn parquet_bytes(dir: &Path) -> Vec<u8> {
    std::fs::write(dir.join("p.csv"), csv_rows(10)).unwrap();
    let output = iqleb()
        .args(["convert", "p.csv", "--to", "parquet"])
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", stderr_of(&output));
    std::fs::read(dir.join("p.parquet")).unwrap()
}

#[test]
fn a_standard_input_copy_that_cannot_start_its_reader_thread_copies_on_the_calling_thread() {
    let dir = tempfile::tempdir().unwrap();
    open_directory(dir.path());
    let input = parquet_bytes(dir.path());
    let temp = dir.path().join("tmp");
    std::fs::create_dir(&temp).unwrap();
    open_directory(&temp);
    let args = [
        "convert", "-", "--from", "parquet", "--to", "jsonl", "-o", "-",
    ];
    let limited = run_limited_input(
        dir.path(),
        1,
        &[("TMPDIR", temp.to_str().unwrap())],
        &args,
        &input,
    );
    assert!(limited.status.success(), "{}", stderr_of(&limited));
    assert_eq!(limited.stdout.iter().filter(|b| **b == b'\n').count(), 10);
    assert!(listing(&temp).is_empty(), "{:?}", listing(&temp));
}

fn assert_limited_matches_unlimited(dir: &Path, env: &[(&str, &str)], args: &[&str], output: &str) {
    let limited = run_limited_with(dir, 1, env, args);
    assert!(limited.status.success(), "{}", stderr_of(&limited));
    let inline = std::fs::read(dir.join(output)).unwrap();
    std::fs::remove_file(dir.join(output)).unwrap();
    let plain = iqleb()
        .args(args)
        .envs(env.iter().copied())
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(plain.status.success(), "{}", stderr_of(&plain));
    assert_eq!(std::fs::read(dir.join(output)).unwrap(), inline);
}

fn workbook(path: &Path, rows: u32) {
    let mut workbook = rust_xlsxwriter::Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.write_string(0, 0, "id").unwrap();
    sheet.write_string(0, 1, "name").unwrap();
    for row in 1..=rows {
        sheet.write_number(row, 0, f64::from(row)).unwrap();
        sheet.write_string(row, 1, format!("row {row}")).unwrap();
    }
    workbook.save(path).unwrap();
}

#[test]
fn a_workbook_that_cannot_start_its_reader_thread_converts_to_the_same_bytes() {
    let dir = tempfile::tempdir().unwrap();
    open_directory(dir.path());
    workbook(&dir.path().join("w.xlsx"), 2000);
    for env in [&[][..], &[("IQLEB_XLSX_TEST_BATCH_LIMIT", "256")][..]] {
        assert_limited_matches_unlimited(
            dir.path(),
            env,
            &["convert", "w.xlsx", "--to", "parquet", "--jobs", "1"],
            "w.parquet",
        );
        std::fs::remove_file(dir.path().join("w.parquet")).unwrap();
    }
}

#[test]
fn a_sqlite_file_that_cannot_start_its_reader_thread_converts_to_the_same_bytes() {
    let dir = tempfile::tempdir().unwrap();
    open_directory(dir.path());
    let db = dir.path().join("d.sqlite");
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute_batch(
        "CREATE TABLE t(a INTEGER, b TEXT);
         WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 2000)
         INSERT INTO t SELECT i, 'row ' || i FROM n;",
    )
    .unwrap();
    conn.close().unwrap();
    std::fs::set_permissions(&db, std::fs::Permissions::from_mode(0o644)).unwrap();
    for env in [&[][..], &[("IQLEB_SQLITE_TEST_BATCH_LIMIT", "4096")][..]] {
        for to in ["parquet", "jsonl"] {
            let output = format!("d.{to}");
            assert_limited_matches_unlimited(
                dir.path(),
                env,
                &["convert", "d.sqlite", "--to", to],
                &output,
            );
            std::fs::remove_file(dir.path().join(output)).unwrap();
        }
    }
}

#[test]
fn a_workbook_output_verified_by_counts_under_a_thread_limit_passes() {
    let dir = tempfile::tempdir().unwrap();
    open_directory(dir.path());
    std::fs::write(dir.path().join("a.csv"), csv_rows(500)).unwrap();
    assert_limited_matches_unlimited(
        dir.path(),
        &[],
        &[
            "convert",
            "a.csv",
            "--to",
            "xlsx",
            "--verify=counts",
            "--jobs",
            "1",
        ],
        "a.xlsx",
    );
}

#[test]
fn a_sqlite_path_that_is_a_directory_keeps_its_sentence_under_a_thread_limit() {
    let dir = tempfile::tempdir().unwrap();
    open_directory(dir.path());
    std::fs::create_dir(dir.path().join("d.sqlite")).unwrap();
    open_directory(&dir.path().join("d.sqlite"));
    let args = ["convert", "d.sqlite", "--to", "jsonl"];
    let limited = run_limited(dir.path(), 1, &args);
    let plain = iqleb().args(args).current_dir(dir.path()).output().unwrap();
    assert!(!plain.status.success());
    assert_eq!(limited.status.code(), plain.status.code());
    assert_eq!(stderr_of(&limited), stderr_of(&plain));
}

#[test]
fn a_sqlite_file_whose_spool_cannot_be_created_keeps_the_operating_system_sentence() {
    let dir = tempfile::tempdir().unwrap();
    open_directory(dir.path());
    std::fs::write(dir.path().join("d.sqlite"), sqlite_bytes()).unwrap();
    std::fs::set_permissions(
        dir.path().join("d.sqlite"),
        std::fs::Permissions::from_mode(0o644),
    )
    .unwrap();
    let missing = dir.path().join("missing");
    let output = run_limited_with(
        dir.path(),
        1,
        &[("TMPDIR", missing.to_str().unwrap())],
        &["convert", "d.sqlite", "--to", "jsonl"],
    );
    let stderr = stderr_of(&output);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("in the temporary directory"), "{stderr}");
    assert!(stderr.contains("(os error 2)"), "{stderr}");
    assert!(!stderr.contains("damaged"), "{stderr}");
    assert_nothing_left(dir.path(), "d.sqlite");
}
