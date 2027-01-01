use crate::common;
use crate::images_support::{flat, write_image};

use common::{
    iqleb, no_staging_file_remains, run_between, run_on_last, run_on_two, stderr_of, write_file,
};
use std::path::{Path, PathBuf};

const KEPT: &[u8] = b"existing destination";

fn long_decimal_csv(dir: &Path) -> PathBuf {
    write_file(dir, "ids.csv", "id,big\n1,0.1234567890123456789\n")
}

fn clean_csv(dir: &Path) -> PathBuf {
    write_file(dir, "clean.csv", "id,name\n1,ada\n2,grace\n")
}

fn transparent_png(dir: &Path) -> PathBuf {
    write_image(dir, "clear.png", &flat(4, [255, 0, 0, 0]))
}

#[test]
fn decimal_precision_loss_to_xlsx_is_refused_and_keeps_the_destination() {
    let dir = tempfile::tempdir().unwrap();
    let input = long_decimal_csv(dir.path());
    let out = write_file(dir.path(), "ids.xlsx", KEPT);

    let output = iqleb()
        .arg("convert")
        .arg(&input)
        .args(["--to", "xlsx", "--fail-on-loss", "--overwrite", "-o"])
        .arg(&out)
        .output()
        .unwrap();

    assert!(!output.status.success());
    let stderr = stderr_of(&output);
    assert!(stderr.contains("decimalPrecision"), "{stderr}");
    assert_eq!(std::fs::read(&out).unwrap(), KEPT);
    assert!(no_staging_file_remains(dir.path()));
}

#[test]
fn without_the_flag_the_same_conversion_finishes_with_the_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = long_decimal_csv(dir.path());
    let out = dir.path().join("ids.xlsx");

    let output = run_on_last(&["convert"], &input, &["--to", "xlsx", "-o"], &out);

    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(
        stderr_of(&output).contains("note:"),
        "{}",
        stderr_of(&output)
    );
    assert!(out.exists());
}

#[test]
fn leaving_stata_labels_out_is_a_loss_the_flag_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let fixture = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../core/tests/fixtures/stata/labelled_118_le.dta"
    );
    let input = dir.path().join("survey.dta");
    std::fs::copy(fixture, &input).unwrap();
    let out = dir.path().join("survey.csv");
    let convert = |flags: &[&str]| {
        iqleb()
            .arg("convert")
            .arg(&input)
            .args(["--to", "csv"])
            .args(flags)
            .arg("-o")
            .arg(&out)
            .output()
            .unwrap()
    };

    let refused = convert(&["--fail-on-loss"]);
    assert!(!refused.status.success());
    assert!(
        stderr_of(&refused).contains("labelsLeftOut"),
        "{}",
        stderr_of(&refused)
    );
    assert!(!out.exists());
    assert!(no_staging_file_remains(dir.path()));

    let written = convert(&[]);
    let stderr = stderr_of(&written);
    assert!(written.status.success(), "{stderr}");
    assert!(
        stderr.contains("Left out the labels of 2 columns"),
        "{stderr}"
    );
    assert!(!stderr.contains("kept as column metadata"), "{stderr}");
}

#[test]
fn json_names_the_refused_file_and_the_loss_kinds() {
    let dir = tempfile::tempdir().unwrap();
    let input = long_decimal_csv(dir.path());
    let out = dir.path().join("ids.xlsx");

    let output = iqleb()
        .args(["convert", "--json"])
        .arg(&input)
        .args(["--to", "xlsx", "--fail-on-loss", "-o"])
        .arg(&out)
        .output()
        .unwrap();

    assert!(!output.status.success());
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let result = &value["results"][0];
    assert_eq!(result["status"], "failed");
    assert_eq!(result["errorKind"], "fidelity-loss");
    assert_eq!(result["output"], out.to_string_lossy().as_ref());
    assert_eq!(result["errorFields"]["kinds"], "decimalPrecision");
    assert!(!out.exists());
    assert!(no_staging_file_remains(dir.path()));
}

#[test]
fn a_batch_refuses_only_the_lossy_file() {
    let dir = tempfile::tempdir().unwrap();
    let lossy = long_decimal_csv(dir.path());
    let clean = clean_csv(dir.path());

    let output = iqleb()
        .args(["convert", "--json", "--to", "xlsx", "--fail-on-loss"])
        .arg(&lossy)
        .arg(&clean)
        .output()
        .unwrap();

    assert!(!output.status.success());
    assert!(!dir.path().join("ids.xlsx").exists());
    assert!(dir.path().join("clean.xlsx").exists());
}

#[test]
fn a_lossless_tabular_conversion_is_identical_with_the_flag() {
    let dir = tempfile::tempdir().unwrap();
    let input = clean_csv(dir.path());
    let plain = dir.path().join("plain.xlsx");
    let strict = dir.path().join("strict.xlsx");

    for (out, flag) in [(&plain, false), (&strict, true)] {
        let mut command = iqleb();
        command.arg("convert").arg(&input).args(["--to", "xlsx"]);
        if flag {
            command.arg("--fail-on-loss");
        }
        let output = command.arg("-o").arg(out).output().unwrap();
        assert!(output.status.success(), "{}", stderr_of(&output));
        assert!(!stderr_of(&output).contains("note:"));
    }
    assert_eq!(
        std::fs::metadata(&plain).unwrap().len(),
        std::fs::metadata(&strict).unwrap().len()
    );
}

#[test]
fn flattened_transparency_is_refused_and_keeps_the_destination() {
    let dir = tempfile::tempdir().unwrap();
    let input = transparent_png(dir.path());
    let out = write_file(dir.path(), "clear.jpg", KEPT);

    let output = iqleb()
        .arg("convert")
        .arg(&input)
        .args(["--to", "jpg", "--fail-on-loss", "--overwrite", "-o"])
        .arg(&out)
        .output()
        .unwrap();

    assert!(!output.status.success());
    assert!(stderr_of(&output).contains("transparencyFlattened"));
    assert_eq!(std::fs::read(&out).unwrap(), KEPT);
    assert!(no_staging_file_remains(dir.path()));
}

#[test]
fn lossless_image_conversions_are_unchanged_by_the_flag() {
    let dir = tempfile::tempdir().unwrap();
    let input = transparent_png(dir.path());
    let plain = dir.path().join("plain.webp");
    let strict = dir.path().join("strict.webp");

    for (out, flag) in [(&plain, false), (&strict, true)] {
        let mut command = iqleb();
        command
            .arg("convert")
            .arg(&input)
            .args(["--to", "webp", "--lossless"]);
        if flag {
            command.arg("--fail-on-loss");
        }
        let output = command.arg("-o").arg(out).output().unwrap();
        assert!(output.status.success(), "{}", stderr_of(&output));
    }
    assert_eq!(
        std::fs::read(&plain).unwrap(),
        std::fs::read(&strict).unwrap()
    );
}

#[test]
fn the_flag_is_refused_with_output_to_stdout() {
    let dir = tempfile::tempdir().unwrap();
    let input = clean_csv(dir.path());

    let output = run_between(
        &["convert"],
        &input,
        &["--to", "csv", "--fail-on-loss", "-o", "-"],
    );

    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(
        stderr_of(&output).contains("--fail-on-loss can't be combined with writing to stdout."),
        "{}",
        stderr_of(&output)
    );
}

pub(crate) fn tagged_png(dir: &Path) -> PathBuf {
    let plain = write_image(dir, "plain.png", &flat(4, [9, 9, 9, 255]));
    let mut bytes = std::fs::read(&plain).unwrap();
    bytes.splice(33..33, *b"\x00\x00\x00\x04cICP\t\x10\x00\x01M##\xfe");
    let path = dir.join("shot.png");
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn a_dropped_colour_profile_in_pdf_output_is_refused_and_keeps_the_destination() {
    let dir = tempfile::tempdir().unwrap();
    let input = tagged_png(dir.path());
    let out = write_file(dir.path(), "shot.pdf", KEPT);

    let plain = run_on_last(&["convert"], &input, &["-o"], dir.path().join("plain.pdf"));
    assert!(plain.status.success(), "{}", stderr_of(&plain));
    assert!(stderr_of(&plain).contains("Colour profile dropped"));

    let output = iqleb()
        .arg("convert")
        .arg(&input)
        .args(["--to", "pdf", "--fail-on-loss", "--overwrite", "-o"])
        .arg(&out)
        .output()
        .unwrap();

    assert!(!output.status.success());
    assert!(stderr_of(&output).contains("colorProfileDropped"));
    assert_eq!(std::fs::read(&out).unwrap(), KEPT);
    assert!(no_staging_file_remains(dir.path()));
}

#[test]
fn combining_images_under_the_policy_refuses_a_lossy_pdf() {
    let dir = tempfile::tempdir().unwrap();
    let input = tagged_png(dir.path());
    let out = dir.path().join("album.pdf");

    let output = run_on_last(
        &["convert"],
        &input,
        &["--combine", "--fail-on-loss", "-o"],
        &out,
    );

    assert!(!output.status.success());
    assert!(stderr_of(&output).contains("colorProfileDropped"));
    assert!(!out.exists());
}

#[test]
fn stdin_to_a_file_is_covered_by_the_policy() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("ids.xlsx");

    let output = common::run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "csv",
            "--to",
            "xlsx",
            "--fail-on-loss",
            "-o",
            out.to_str().unwrap(),
        ],
        "id\n0.1234567890123456789\n",
    );

    assert!(!output.status.success());
    assert!(stderr_of(&output).contains("decimalPrecision"));
    assert!(!out.exists());
}

#[test]
fn a_table_fan_out_refuses_only_the_lossy_table() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("two.sqlite");
    let connection = rusqlite::Connection::open(&db).unwrap();
    connection
        .execute_batch(
            "CREATE TABLE big (v REAL); INSERT INTO big VALUES (9e999);
             CREATE TABLE small (id INTEGER); INSERT INTO small VALUES (1);",
        )
        .unwrap();
    drop(connection);

    let output = iqleb()
        .arg("convert")
        .arg(&db)
        .args(["--table", "all", "--to", "xlsx", "--fail-on-loss"])
        .output()
        .unwrap();

    assert!(!output.status.success(), "{}", stderr_of(&output));
    assert!(stderr_of(&output).contains("nonFiniteEmptied"));
    let written = common::outputs_named(dir.path(), "xlsx");
    assert_eq!(written.len(), 1, "{written:?}");
    assert!(written[0].contains("small"), "{written:?}");
}

const REFUSAL: &str = "--fail-on-loss doesn't apply to document conversions to";

fn markdown(dir: &Path, name: &str) -> PathBuf {
    write_file(dir, name, "# Title\n\nbody\n")
}

#[test]
fn a_docx_to_markdown_conversion_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let input = markdown(dir.path(), "d.md");
    let docx = dir.path().join("d.docx");
    let made = run_on_last(&["convert"], &input, &["--to", "docx", "-o"], &docx);
    assert!(made.status.success(), "{}", stderr_of(&made));
    let out = dir.path().join("back.html");

    let output = run_on_last(
        &["convert"],
        &docx,
        &["--to", "html", "--fail-on-loss", "-o"],
        &out,
    );

    assert!(!output.status.success());
    assert!(stderr_of(&output).contains(REFUSAL));
    assert!(stderr_of(&output).contains("d.docx' is a DOCX document."));
    assert!(!out.exists());
}

#[test]
fn json_reports_the_refused_document() {
    let dir = tempfile::tempdir().unwrap();
    let input = markdown(dir.path(), "d.md");

    let output = run_between(
        &["convert", "--json"],
        &input,
        &["--to", "html", "--fail-on-loss"],
    );

    assert!(!output.status.success());
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let result = &value["results"][0];
    assert_eq!(result["status"], "failed");
    let error = result["error"].as_str().unwrap();
    assert!(error.contains(&format!("{REFUSAL} HTML yet")), "{value}");
    assert!(error.contains("d.md' is a Markdown document."), "{value}");
    assert!(!dir.path().join("d.html").exists());
    assert!(no_staging_file_remains(dir.path()));
}

#[test]
fn a_batch_refuses_the_document_and_converts_nothing_it_was_not_asked_to() {
    let dir = tempfile::tempdir().unwrap();
    let doc = markdown(dir.path(), "d.md");
    let table = clean_csv(dir.path());

    let output = run_on_two(&["convert", "--to", "html", "--fail-on-loss"], &doc, &table);

    assert!(!output.status.success());
    assert!(
        stderr_of(&output).contains(REFUSAL),
        "{}",
        stderr_of(&output)
    );
    assert!(common::outputs_named(dir.path(), "html").is_empty());
}

#[test]
fn output_dir_and_stdin_routes_refuse_documents() {
    let dir = tempfile::tempdir().unwrap();
    let doc = markdown(dir.path(), "d.md");
    let second = markdown(dir.path(), "e.md");
    let out_dir = dir.path().join("out");

    let output = iqleb()
        .args(["convert", "--to", "html", "--fail-on-loss", "--output-dir"])
        .arg(&out_dir)
        .arg(&doc)
        .arg(&second)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(
        stderr_of(&output).contains(REFUSAL),
        "{}",
        stderr_of(&output)
    );
    assert!(!out_dir.exists());

    let piped = dir.path().join("piped.html");
    let output = common::run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "md",
            "--to",
            "html",
            "--fail-on-loss",
            "-o",
            piped.to_str().unwrap(),
        ],
        "# Title\n",
    );
    assert!(!output.status.success());
    assert!(
        stderr_of(&output).contains(REFUSAL),
        "{}",
        stderr_of(&output)
    );
    assert!(!piped.exists());
}

#[test]
fn a_dry_run_plans_a_lossy_conversion_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let input = long_decimal_csv(dir.path());

    let output = iqleb()
        .arg("convert")
        .arg(&input)
        .args(["--to", "xlsx", "--fail-on-loss", "--dry-run"])
        .output()
        .unwrap();

    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(common::stdout_of(&output).contains("ids.xlsx"));
    assert!(!dir.path().join("ids.xlsx").exists());
}
