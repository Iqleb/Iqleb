use crate::common;
use crate::temp_folder_text;

use common::{core_fixture, iqleb, write_file};
use std::path::Path;
use std::process::Output;

const REMEDY: &str = "Free space there, make it writable, or point TMPDIR (TMP on Windows) at another folder, then try again.";

fn json_result(output: &Output) -> serde_json::Value {
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|e| {
        panic!(
            "{e}: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    });
    value["results"][0].clone()
}

fn staged_text_xlsx(dir: &Path) -> std::path::PathBuf {
    let mut workbook = rust_xlsxwriter::Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.write_string(0, 0, "a").unwrap();
    sheet.write_string(1, 0, "x").unwrap();
    let path = dir.join("ss.xlsx");
    workbook.save(&path).unwrap();
    path
}

fn two_sheet_xlsx(dir: &Path) -> std::path::PathBuf {
    let mut workbook = rust_xlsxwriter::Workbook::new();
    for name in ["one", "two"] {
        let sheet = workbook.add_worksheet().set_name(name).unwrap();
        sheet.write_string(0, 0, "a").unwrap();
        sheet.write_string(1, 0, "x").unwrap();
    }
    let path = dir.join("two.xlsx");
    workbook.save(&path).unwrap();
    path
}

fn xlsb() -> std::path::PathBuf {
    core_fixture("error-cells/errors.xlsb")
}

fn staged_cases(dir: &Path) -> Vec<(std::path::PathBuf, &'static str, &'static str)> {
    vec![
        (staged_text_xlsx(dir), "csv", "the workbook's text table"),
        (xlsb(), "csv", "the workbook's integer cell table"),
        (
            write_file(dir, "t.md", "# T\n\nhello\n"),
            "docx",
            "the staged DOCX package",
        ),
        (
            write_file(dir, "t.csv", "a,b\n1,2\n"),
            "xlsx",
            "the workbook's staged rows",
        ),
        (
            write_file(dir, "t.json", "[{\"a\":1}]"),
            "xlsx",
            "the workbook's staged rows",
        ),
        (
            write_file(dir, "t.jsonl", "{\"a\":1}\n"),
            "xlsx",
            "the workbook's staged rows",
        ),
        (
            core_fixture("pdf/rectangular-table.pdf"),
            "xlsx",
            "the workbook's staged rows",
        ),
    ]
}

fn run_with_temp(input: &Path, to: &str, temp: &Path, out: &Path) -> Output {
    iqleb()
        .args(["convert", "--json"])
        .arg(input)
        .args(["--to", to, "-o"])
        .arg(out)
        .env("TMPDIR", temp)
        .env("TMP", temp)
        .env("TEMP", temp)
        .output()
        .unwrap()
}

#[test]
fn every_staged_format_words_an_unusable_temp_folder_the_same_way() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("no-such-temp-folder");
    for (input, to, what) in staged_cases(dir.path()) {
        let out = dir.path().join(format!("out.{to}"));
        let result = json_result(&run_with_temp(&input, to, &missing, &out));
        let folder = temp_folder_text::reported(&missing);
        let cause = temp_folder_text::cause(&missing);
        assert_eq!(result["status"], "failed", "{input:?} {result}");
        assert_eq!(result["errorKind"], "write-failed", "{input:?} {result}");
        assert_eq!(result["errorFields"]["path"], folder, "{input:?} {result}");
        assert_eq!(
            result["error"],
            format!(
                "Failed while writing '{folder}': couldn't write {what} in the temporary directory {folder}: {cause}. {REMEDY}"
            ),
            "{input:?}"
        );
    }
}

#[test]
fn standard_input_words_an_unusable_temp_folder_like_the_other_staged_formats() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("no-such-temp-folder");
    let temp = missing.to_str().unwrap();
    let output = common::run_with_stdin_env(
        &["convert", "-", "--from", "csv", "--to", "json", "-o", "-"],
        &[("TMPDIR", temp), ("TMP", temp), ("TEMP", temp)],
        "a\n1\n",
    );
    let text = common::stderr_of(&output);
    let folder = temp_folder_text::reported(&missing);
    let cause = temp_folder_text::cause(&missing);
    assert!(
        text.contains(&format!(
            "Failed while writing '{folder}': couldn't write standard input's temporary copy in the temporary directory {folder}: {cause}. {REMEDY}"
        )),
        "{text}"
    );
}

#[cfg(unix)]
fn under_size_limit(input: &Path, to: &str, temp: &Path, out: &Path) -> Output {
    std::process::Command::new("sh")
        .args(["-c", "trap '' XFSZ; ulimit -f 20; exec \"$@\"", "sh"])
        .arg(iqleb().get_program())
        .args(["convert", "--json"])
        .arg(input)
        .args(["--to", to, "-o"])
        .arg(out)
        .env("TMPDIR", temp)
        .output()
        .unwrap()
}

fn rows_csv(dir: &Path) -> std::path::PathBuf {
    let mut text = String::from("a,b\n");
    for row in 0..60_000 {
        text.push_str(&format!("{row},name{row}\n"));
    }
    write_file(dir, "rows.csv", text)
}

fn noise_png(dir: &Path) -> std::path::PathBuf {
    let mut state = 1u32;
    let pixels = image::RgbImage::from_fn(300, 300, |_, _| {
        let mut next = || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        };
        image::Rgb([next(), next(), next()])
    });
    let path = dir.join("noise.png");
    pixels.save(&path).unwrap();
    path
}

#[cfg(unix)]
#[test]
fn a_size_limit_failure_is_the_system_text_in_every_output_format() {
    let dir = tempfile::tempdir().unwrap();
    let temp = dir.path().join("tmp");
    std::fs::create_dir(&temp).unwrap();
    let rows = rows_csv(dir.path());
    let noise = noise_png(dir.path());
    let tabular = ["tsv", "json", "jsonl", "parquet", "arrow"];
    let images = ["png", "tiff", "bmp", "webp", "gif", "jpeg", "pdf"];
    let cases = tabular
        .iter()
        .map(|to| (&rows, *to))
        .chain(images.iter().map(|to| (&noise, *to)));
    for (input, to) in cases {
        let out = dir.path().join(format!("out.{to}"));
        let result = json_result(&under_size_limit(input, to, &temp, &out));
        assert_eq!(result["status"], "failed", "{to} {result}");
        assert_eq!(result["errorKind"], "write-failed", "{to} {result}");
        assert_eq!(
            result["error"],
            format!(
                "Failed while writing '{}': {}",
                out.display(),
                std::io::Error::from_raw_os_error(27)
            ),
            "{to}"
        );
    }
}

#[cfg(unix)]
#[test]
fn an_xlsx_size_limit_failure_names_the_temp_folder_with_the_system_text() {
    let dir = tempfile::tempdir().unwrap();
    let temp = dir.path().join("tmp");
    std::fs::create_dir(&temp).unwrap();
    let out = dir.path().join("out.xlsx");
    let result = json_result(&under_size_limit(
        &rows_csv(dir.path()),
        "xlsx",
        &temp,
        &out,
    ));
    let folder = temp.display();
    assert_eq!(result["errorKind"], "write-failed", "{result}");
    assert_eq!(
        result["errorFields"]["path"],
        folder.to_string(),
        "{result}"
    );
    assert_eq!(
        result["error"],
        format!(
            "Failed while writing '{folder}': couldn't write the workbook's staged rows in the temporary directory {folder}: {}. {REMEDY}",
            std::io::Error::from_raw_os_error(27)
        )
    );
}

#[cfg(unix)]
#[test]
#[ignore = "SIGXFSZ ends the process with status 153 and leaves the staged file; no std-only guard exists"]
fn an_untrapped_file_size_limit_fails_like_a_full_disk_and_leaves_no_staged_file() {
    let dir = tempfile::tempdir().unwrap();
    let rows = rows_csv(dir.path());
    let out = dir.path().join("out.parquet");
    let result = std::process::Command::new("sh")
        .args(["-c", "ulimit -f 2; exec \"$@\"", "sh"])
        .arg(iqleb().get_program())
        .args(["convert", "--json"])
        .arg(&rows)
        .args(["--to", "parquet", "-o"])
        .arg(&out)
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(1), "{:?}", result.status);
    let text = String::from_utf8_lossy(&result.stdout);
    assert!(text.contains("Failed while writing"), "{text}");
    let staged: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".iqleb-tmp"))
        .collect();
    assert!(staged.is_empty(), "{staged:?}");
}

#[test]
fn healthy_conversions_with_a_usable_temp_folder_still_succeed() {
    let dir = tempfile::tempdir().unwrap();
    let temp = dir.path().join("tmp");
    std::fs::create_dir(&temp).unwrap();
    let rows = rows_csv(dir.path());
    let noise = noise_png(dir.path());
    let cases = [
        (&rows, "xlsx"),
        (&rows, "parquet"),
        (&rows, "arrow"),
        (&noise, "png"),
        (&noise, "jpeg"),
    ];
    for (input, to) in cases {
        let out = dir.path().join(format!("out.{to}"));
        let result = json_result(&run_with_temp(input, to, &temp, &out));
        assert_eq!(result["status"], "converted", "{to} {result}");
        assert!(out.is_file(), "{to}");
    }
}

#[test]
fn sheet_all_and_inspect_word_an_unusable_temp_folder_like_a_single_conversion() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("no-such-temp-folder");
    let input = two_sheet_xlsx(dir.path());
    let folder = temp_folder_text::reported(&missing);
    let expected_start = format!("Failed while writing '{folder}'");
    let sheet_all = iqleb()
        .args(["convert", "--json", "--sheet", "all", "--to", "csv"])
        .arg(&input)
        .env("TMPDIR", &missing)
        .env("TMP", &missing)
        .env("TEMP", &missing)
        .output()
        .unwrap();
    let result = json_result(&sheet_all);
    assert_eq!(result["errorKind"], "write-failed", "{result}");
    assert_eq!(result["errorFields"]["path"], folder, "{result}");
    assert!(
        result["error"]
            .as_str()
            .unwrap()
            .starts_with(&expected_start),
        "{result}"
    );
    let inspect = iqleb()
        .arg("inspect")
        .arg(&input)
        .env("TMPDIR", &missing)
        .env("TMP", &missing)
        .env("TEMP", &missing)
        .output()
        .unwrap();
    let text = common::stderr_of(&inspect);
    assert!(text.starts_with(&expected_start), "{text}");
}
