#![cfg(unix)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use crate::common::{iqleb, stderr_of, utf16le, write_file};
use crate::docx::write_stored_zip;

fn big_csv(dir: &Path, name: &str) -> PathBuf {
    let mut text = String::from("id,name,val,note\n");
    for i in 0..400_000 {
        text.push_str(&format!("{i},name{i},{i}.5,some text value {}\n", i % 1000));
    }
    write_file(dir, name, text)
}

fn staged(dir: &Path, prefix: &str, suffix: &str) -> Vec<String> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(prefix) && name.ends_with(suffix))
        .collect()
}

fn spawn(command: &mut Command) -> Child {
    command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn iqleb")
}

fn interrupt_once_staged(child: &mut Child, dir: &Path, prefix: &str, suffix: &str) {
    signal_staged(child, dir, prefix, suffix, &["INT"]);
}

fn signal_staged(child: &mut Child, dir: &Path, prefix: &str, suffix: &str, signals: &[&str]) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while staged(dir, prefix, suffix).is_empty() {
        assert!(
            child.try_wait().unwrap().is_none(),
            "iqleb exited before it staged anything in {}",
            dir.display()
        );
        assert!(
            Instant::now() < deadline,
            "nothing was staged in {}",
            dir.display()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    for signal in signals {
        let kill = Command::new("kill")
            .arg(format!("-{signal}"))
            .arg(child.id().to_string())
            .status()
            .unwrap();
        assert!(kill.success());
    }
}

fn wait_for_staged_bytes(child: &mut Child, dir: &Path) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while !std::fs::read_dir(dir).unwrap().flatten().any(|entry| {
        entry.file_name().to_string_lossy().ends_with(".iqleb-tmp")
            && entry.metadata().is_ok_and(|meta| meta.len() > 0)
    }) {
        assert!(child.try_wait().unwrap().is_none(), "iqleb exited early");
        assert!(Instant::now() < deadline, "no bytes were staged");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn finish(child: Child) -> Output {
    finish_within(child, Duration::from_secs(60))
}

fn assert_cancelled(output: &Output) {
    let stderr = stderr_of(output);
    assert_eq!(output.status.code(), Some(130), "{stderr}");
    assert!(stderr.to_lowercase().contains("cancelled"), "{stderr}");
}

#[test]
fn interrupting_a_single_conversion_removes_its_staged_output() {
    let dir = tempfile::tempdir().unwrap();
    let input = big_csv(dir.path(), "big.csv");
    let mut child = spawn(
        iqleb()
            .arg("convert")
            .arg(&input)
            .args(["--to", "jsonl"])
            .stdin(Stdio::null()),
    );

    interrupt_once_staged(&mut child, dir.path(), ".", ".iqleb-tmp");
    let output = finish(child);

    assert_cancelled(&output);
    assert_eq!(staged(dir.path(), ".", ".iqleb-tmp"), Vec::<String>::new());
    assert!(!dir.path().join("big.jsonl").exists());
}

#[test]
fn interrupting_while_the_workbook_is_saved_stops_at_the_encode_checkpoint() {
    let dir = tempfile::tempdir().unwrap();
    let input = big_csv(dir.path(), "big.csv");
    let mut child = spawn(
        iqleb()
            .arg("convert")
            .arg(&input)
            .args(["--to", "xlsx"])
            .stdin(Stdio::null()),
    );

    wait_for_staged_bytes(&mut child, dir.path());
    signal_staged(&mut child, dir.path(), ".", ".iqleb-tmp", &["INT"]);
    let output = finish(child);

    assert_eq!(output.status.code(), Some(130));
    assert_eq!(
        stderr_of(&output),
        format!(
            "Converting '{}' was cancelled at the encode checkpoint \u{2014} nothing was written to the destination.\n",
            input.display()
        )
    );
    assert_eq!(staged(dir.path(), ".", ".iqleb-tmp"), Vec::<String>::new());
    assert!(!dir.path().join("big.xlsx").exists());
}

#[test]
fn cancelling_a_batch_that_already_refused_a_lossy_file_exits_as_cancelled() {
    let dir = tempfile::tempdir().unwrap();
    let lossy = write_file(dir.path(), "ids.csv", "id\n0.1234567890123456789\n");
    let small = write_file(dir.path(), "small.csv", "id\n1\n");
    let big = big_csv(dir.path(), "big.csv");
    let mut child = spawn(
        iqleb()
            .arg("convert")
            .args([&lossy, &small, &big])
            .args(["--to", "xlsx", "--fail-on-loss", "--jobs", "1"])
            .stdin(Stdio::null()),
    );

    while !dir.path().join("small.xlsx").exists() {
        assert!(child.try_wait().unwrap().is_none(), "iqleb exited early");
        std::thread::sleep(Duration::from_millis(1));
    }
    wait_for_staged_bytes(&mut child, dir.path());
    signal_staged(&mut child, dir.path(), ".", ".iqleb-tmp", &["INT"]);
    let output = finish(child);

    assert_eq!(output.status.code(), Some(130), "{}", stderr_of(&output));
    assert!(stderr_of(&output).contains("decimalPrecision"));
}

#[test]
fn cancelling_a_batch_of_workbooks_prints_only_the_cancelled_summary() {
    let dir = tempfile::tempdir().unwrap();
    let small = write_file(dir.path(), "small.csv", "id,name\n1,a\n2,b\n");
    let first = big_csv(dir.path(), "a.csv");
    let second = big_csv(dir.path(), "b.csv");
    let mut child = spawn(
        iqleb()
            .arg("convert")
            .args([&small, &first, &second])
            .args(["--to", "xlsx"])
            .stdin(Stdio::null()),
    );

    while !dir.path().join("small.xlsx").exists() {
        assert!(child.try_wait().unwrap().is_none(), "iqleb exited early");
        std::thread::sleep(Duration::from_millis(1));
    }
    wait_for_staged_bytes(&mut child, dir.path());
    signal_staged(&mut child, dir.path(), ".", ".iqleb-tmp", &["TERM"]);
    let output = finish(child);

    assert_eq!(output.status.code(), Some(130));
    assert_eq!(
        stderr_of(&output),
        "Cancelled after 1 of 3 conversions \u{2014} nothing was written for the rest.\n"
    );
    assert_eq!(staged(dir.path(), ".", ".iqleb-tmp"), Vec::<String>::new());
    assert!(!dir.path().join("a.xlsx").exists());
    assert!(!dir.path().join("b.xlsx").exists());
}

#[test]
fn interrupting_a_parallel_batch_removes_every_staged_output() {
    let dir = tempfile::tempdir().unwrap();
    let first = big_csv(dir.path(), "big.csv");
    let second = dir.path().join("big2.csv");
    std::fs::copy(&first, &second).unwrap();
    let out = dir.path().join("out");
    let mut child = spawn(
        iqleb()
            .arg("convert")
            .arg(&first)
            .arg(&second)
            .args(["--to", "jsonl", "-j", "2", "--output-dir"])
            .arg(&out)
            .stdin(Stdio::null()),
    );

    interrupt_once_staged(&mut child, &out, ".", ".iqleb-tmp");
    let output = finish(child);

    assert_cancelled(&output);
    assert!(!out.exists());
}

#[test]
fn interrupting_while_standard_input_is_staged_removes_the_staged_copy() {
    let dir = tempfile::tempdir().unwrap();
    let temp = dir.path().join("tmp");
    std::fs::create_dir(&temp).unwrap();
    let (mut child, mut stdin) = stall_standard_input(&temp);

    interrupt_once_staged(&mut child, &temp, "iqleb-stdin-", ".csv");
    let feeder = std::thread::spawn(move || {
        while stdin
            .write_all(b"2,b\n")
            .and_then(|()| stdin.flush())
            .is_ok()
        {
            std::thread::sleep(Duration::from_millis(10));
        }
    });
    let output = finish(child);
    feeder.join().unwrap();

    assert_cancelled(&output);
    assert_eq!(staged(&temp, "", ""), Vec::<String>::new());
    assert!(!dir.path().join("stalled.jsonl").exists());
}

#[test]
fn a_second_signal_leaves_no_staged_output_and_no_new_output_dir() {
    for second in ["INT", "TERM", "HUP"] {
        let dir = tempfile::tempdir().unwrap();
        let first = big_csv(dir.path(), "big.csv");
        let second_input = dir.path().join("big2.csv");
        std::fs::copy(&first, &second_input).unwrap();
        let out = dir.path().join("nested").join("out");
        let mut child = spawn(
            iqleb()
                .arg("convert")
                .arg(&first)
                .arg(&second_input)
                .args(["--to", "jsonl", "-j", "2", "--output-dir"])
                .arg(&out)
                .stdin(Stdio::null()),
        );

        signal_staged(&mut child, &out, ".", ".iqleb-tmp", &["INT", second]);
        let output = finish(child);

        assert_eq!(output.status.code(), Some(130), "{}", stderr_of(&output));
        assert!(
            !dir.path().join("nested").exists(),
            "second signal {second}"
        );
    }
}

#[test]
fn a_second_signal_leaves_no_staged_output_next_to_an_explicit_destination() {
    let dir = tempfile::tempdir().unwrap();
    let input = big_csv(dir.path(), "big.csv");
    let destination = dir.path().join("explicit.jsonl");
    let mut child = spawn(
        iqleb()
            .arg("convert")
            .arg(&input)
            .arg("-o")
            .arg(&destination)
            .stdin(Stdio::null()),
    );

    signal_staged(&mut child, dir.path(), ".", ".iqleb-tmp", &["INT", "INT"]);
    let output = finish(child);

    assert_eq!(output.status.code(), Some(130), "{}", stderr_of(&output));
    assert_eq!(staged(dir.path(), ".", ".iqleb-tmp"), Vec::<String>::new());
    assert!(!destination.exists());
}

fn stall_standard_input(temp: &Path) -> (Child, std::process::ChildStdin) {
    let destination = temp.parent().unwrap().join("stalled.jsonl");
    let mut child = spawn(
        iqleb()
            .args(["convert", "-", "--from", "csv", "--to", "jsonl", "-o"])
            .arg(destination)
            .env("TMPDIR", temp)
            .stdin(Stdio::piped()),
    );
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"id,name\n1,a\n").unwrap();
    (child, stdin)
}

fn finish_within(mut child: Child, limit: Duration) -> Output {
    let deadline = Instant::now() + limit;
    while child.try_wait().unwrap().is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("iqleb was still running {limit:?} after the signal");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    child.wait_with_output().unwrap()
}

#[test]
fn one_signal_stops_a_stalled_standard_input_staging() {
    for signal in ["INT", "TERM", "HUP"] {
        let dir = tempfile::tempdir().unwrap();
        let temp = dir.path().join("tmp");
        std::fs::create_dir(&temp).unwrap();
        let (mut child, stdin) = stall_standard_input(&temp);

        signal_staged(&mut child, &temp, "iqleb-stdin-", ".csv", &[signal]);
        let output = finish_within(child, Duration::from_secs(2));
        drop(stdin);

        assert_cancelled(&output);
        assert_eq!(staged(&temp, "", ""), Vec::<String>::new(), "{signal}");
    }
}

#[test]
fn a_second_signal_leaves_no_staged_standard_input() {
    for second in ["INT", "TERM", "HUP"] {
        let dir = tempfile::tempdir().unwrap();
        let temp = dir.path().join("tmp");
        std::fs::create_dir(&temp).unwrap();
        let (mut child, stdin) = stall_standard_input(&temp);

        signal_staged(&mut child, &temp, "iqleb-stdin-", ".csv", &["INT", second]);
        let output = finish_within(child, Duration::from_secs(2));
        drop(stdin);

        assert_eq!(output.status.code(), Some(130), "{}", stderr_of(&output));
        assert_eq!(staged(&temp, "", ""), Vec::<String>::new(), "{second}");
    }
}

fn utf16_xlsx(dir: &Path, name: &str, sheets: usize) -> PathBuf {
    let main = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let office = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let package = "http://schemas.openxmlformats.org/package/2006/relationships";
    let listed: String = (1..=sheets)
        .map(|i| format!(r#"<sheet name="S{i}" sheetId="{i}" r:id="rId{i}"/>"#))
        .collect();
    let related: String = (1..=sheets)
        .map(|i| {
            format!(r#"<Relationship Id="rId{i}" Type="{office}/worksheet" Target="worksheets/sheet{i}.xml"/>"#)
        })
        .collect();
    let rows: String = (2..150_000)
        .map(|r| format!(r#"<row r="{r}"><c r="A{r}"><v>{r}</v></c></row>"#))
        .collect();
    let sheet = utf16le(&format!(
        r#"<worksheet xmlns="{main}"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>h</t></is></c></row>{rows}</sheetData></worksheet>"#
    ));
    let workbook = utf16le(&format!(
        r#"<workbook xmlns="{main}" xmlns:r="{office}"><sheets>{listed}</sheets></workbook>"#
    ));
    let relationships = utf16le(&format!(
        r#"<Relationships xmlns="{package}">{related}</Relationships>"#
    ));
    let mut parts = vec![
        ("xl/workbook.xml", workbook.as_slice()),
        ("xl/_rels/workbook.xml.rels", relationships.as_slice()),
    ];
    let names: Vec<String> = (1..=sheets)
        .map(|i| format!("xl/worksheets/sheet{i}.xml"))
        .collect();
    parts.extend(names.iter().map(|name| (name.as_str(), sheet.as_slice())));
    let path = dir.join(name);
    write_stored_zip(&path, 0, &parts);
    path
}

fn assert_second_signal_leaves_no_temporary_copy(inputs: &[PathBuf], extra: &[&str]) {
    let dir = tempfile::tempdir().unwrap();
    let temp = dir.path().join("tmp");
    let out = dir.path().join("out");
    std::fs::create_dir(&temp).unwrap();
    let mut child = spawn(
        iqleb()
            .arg("convert")
            .args(inputs)
            .args(["--to", "csv", "--output-dir"])
            .arg(&out)
            .args(extra)
            .env("TMPDIR", &temp)
            .stdin(Stdio::null()),
    );

    signal_staged(&mut child, &temp, ".tmp", "", &["INT", "INT"]);
    let output = finish(child);

    assert_eq!(output.status.code(), Some(130), "{}", stderr_of(&output));
    assert_eq!(staged(&temp, "", ""), Vec::<String>::new());
}

#[test]
fn a_second_signal_leaves_no_utf8_copy_of_a_utf16_xlsx() {
    let dir = tempfile::tempdir().unwrap();
    let input = utf16_xlsx(dir.path(), "u16.xlsx", 1);
    assert_second_signal_leaves_no_temporary_copy(&[input], &[]);
}

#[test]
fn a_second_signal_leaves_no_utf8_copy_of_a_utf16_workbook_converted_with_all_sheets() {
    let dir = tempfile::tempdir().unwrap();
    let input = utf16_xlsx(dir.path(), "u16.xlsx", 3);
    assert_second_signal_leaves_no_temporary_copy(&[input], &["--sheet", "all"]);
}

#[test]
fn a_second_signal_leaves_no_utf8_copy_of_a_batch_of_utf16_workbooks() {
    let dir = tempfile::tempdir().unwrap();
    let first = utf16_xlsx(dir.path(), "u16_0.xlsx", 1);
    let mut inputs = vec![first.clone()];
    for i in 1..6 {
        let copy = dir.path().join(format!("u16_{i}.xlsx"));
        std::fs::copy(&first, &copy).unwrap();
        inputs.push(copy);
    }
    assert_second_signal_leaves_no_temporary_copy(&inputs, &["--jobs", "4"]);
}

fn many_sheet_workbook(dir: &Path, sheets: usize) -> PathBuf {
    let mut workbook = rust_xlsxwriter::Workbook::new();
    for n in 0..sheets {
        let sheet = workbook.add_worksheet();
        sheet.set_name(format!("Sh{n}")).unwrap();
        sheet.write_string(0, 0, "a").unwrap();
        sheet.write_string(0, 1, "b").unwrap();
        for row in 1..=20u32 {
            sheet
                .write_number(row, 0, f64::from(row) * n as f64)
                .unwrap();
            sheet.write_string(row, 1, format!("v{row}")).unwrap();
        }
    }
    let path = dir.join("wb300.xlsx");
    workbook.save(&path).unwrap();
    path
}

#[test]
fn back_to_back_signals_leave_no_staged_file_of_a_sheet_all_fan_out() {
    let input_dir = tempfile::tempdir().unwrap();
    many_sheet_workbook(input_dir.path(), 300);
    for _ in 0..25 {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("wb300.xlsx");
        std::fs::copy(input_dir.path().join("wb300.xlsx"), &input).unwrap();
        let mut child = spawn(
            iqleb()
                .arg("convert")
                .arg(&input)
                .args(["--sheet", "all", "--jobs", "4"])
                .stdin(Stdio::null()),
        );

        signal_staged(&mut child, dir.path(), ".", ".iqleb-tmp", &["INT", "TERM"]);
        let output = finish(child);

        assert_eq!(output.status.code(), Some(130), "{}", stderr_of(&output));
        assert_eq!(staged(dir.path(), ".", ".iqleb-tmp"), Vec::<String>::new());
    }
}

#[test]
fn a_run_under_nohup_goes_on_after_a_hangup() {
    let dir = tempfile::tempdir().unwrap();
    let input = big_csv(dir.path(), "big.csv");
    let mut child = spawn(
        Command::new("nohup")
            .arg(iqleb().get_program())
            .arg("convert")
            .arg(&input)
            .args(["--to", "jsonl"])
            .stdin(Stdio::null()),
    );

    signal_staged(&mut child, dir.path(), ".", ".iqleb-tmp", &["HUP"]);
    let output = finish(child);

    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(dir.path().join("big.jsonl").exists());
}

#[cfg(target_os = "linux")]
#[test]
fn a_hangup_cancels_a_run_that_does_not_ignore_it() {
    let dir = tempfile::tempdir().unwrap();
    let input = big_csv(dir.path(), "big.csv");
    let mut child = spawn(
        Command::new("env")
            .arg("--default-signal=HUP")
            .arg(iqleb().get_program())
            .arg("convert")
            .arg(&input)
            .args(["--to", "jsonl"])
            .stdin(Stdio::null()),
    );

    signal_staged(&mut child, dir.path(), ".", ".iqleb-tmp", &["HUP"]);

    assert_cancelled(&finish(child));
}
