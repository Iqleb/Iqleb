use crate::common;

use common::{iqleb, stderr_of, write_file};
use rust_xlsxwriter::Workbook;
use std::path::Path;

const CSV: &str = "a,b\n1,2\n";

fn nested(root: &Path, rel: &str) -> std::path::PathBuf {
    let dir = root.join(rel);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn same_stems_in_different_folders_keep_their_relative_paths() {
    let dir = tempfile::tempdir().unwrap();
    let source = nested(dir.path(), "source");
    write_file(&nested(&source, "2025"), "receipt.csv", CSV);
    write_file(&nested(&source, "2026/q1"), "receipt.csv", CSV);
    write_file(&source, "top.csv", CSV);
    let out = dir.path().join("output");
    let result = iqleb()
        .arg("convert")
        .arg(format!("{}/**/*.csv", source.display()))
        .arg("--source-root")
        .arg(&source)
        .arg("--output-dir")
        .arg(&out)
        .output()
        .unwrap();
    assert!(result.status.success(), "{}", stderr_of(&result));
    for rel in [
        "2025/receipt.parquet",
        "2026/q1/receipt.parquet",
        "top.parquet",
    ] {
        assert!(out.join(rel).is_file(), "{rel}");
    }
    assert!(!source.join("2025/receipt.parquet").exists());
}

#[test]
fn single_input_keeps_its_folder() {
    let dir = tempfile::tempdir().unwrap();
    let source = nested(dir.path(), "source");
    let input = write_file(&nested(&source, "a/b"), "x.csv", CSV);
    let out = dir.path().join("out");
    let result = mirrored_run(&input, &source, &out);
    assert!(result.status.success(), "{}", stderr_of(&result));
    assert!(out.join("a/b/x.parquet").is_file());
}

#[test]
fn input_outside_the_root_fails_alone_and_creates_nothing_for_it() {
    let dir = tempfile::tempdir().unwrap();
    let source = nested(dir.path(), "source");
    let inside = write_file(&nested(&source, "in"), "a.csv", CSV);
    let outside = write_file(&nested(dir.path(), "elsewhere"), "b.csv", CSV);
    let out = dir.path().join("out");
    let result = iqleb()
        .arg("convert")
        .args([&inside, &outside])
        .arg("--source-root")
        .arg(&source)
        .arg("--output-dir")
        .arg(&out)
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(stderr_of(&result).contains("outside --source-root"));
    assert!(out.join("in/a.parquet").is_file());
    assert!(!out.join("elsewhere").exists());
}

#[test]
fn missing_root_and_missing_output_dir_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "a.csv", CSV);
    let result = iqleb()
        .arg("convert")
        .arg(&input)
        .arg("--source-root")
        .arg(dir.path().join("nope"))
        .arg("--output-dir")
        .arg(dir.path().join("out"))
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(stderr_of(&result).contains("is not a folder"));
    let result = iqleb()
        .arg("convert")
        .arg(&input)
        .arg("--source-root")
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(stderr_of(&result).contains("--output-dir"));
}

#[test]
fn output_inside_the_source_tree_is_not_reconverted() {
    let dir = tempfile::tempdir().unwrap();
    let source = nested(dir.path(), "source");
    write_file(&nested(&source, "d"), "a.csv", CSV);
    let out = source.join("out");
    for _ in 0..2 {
        let result = iqleb()
            .args(["convert", "--overwrite"])
            .arg(format!("{}/**/*.*", source.display()))
            .arg("--source-root")
            .arg(&source)
            .arg("--output-dir")
            .arg(&out)
            .output()
            .unwrap();
        assert!(result.status.success(), "{}", stderr_of(&result));
    }
    assert!(out.join("d/a.parquet").is_file());
    assert!(!out.join("d/a.csv").exists());
    assert!(!out.join("out").exists());
}

#[test]
fn skip_existing_applies_per_mirrored_file() {
    let dir = tempfile::tempdir().unwrap();
    let source = nested(dir.path(), "source");
    let a = write_file(&nested(&source, "y1"), "r.csv", CSV);
    let b = write_file(&nested(&source, "y2"), "r.csv", CSV);
    let out = dir.path().join("out");
    nested(&out, "y1");
    std::fs::write(out.join("y1/r.parquet"), b"keep").unwrap();
    let result = iqleb()
        .arg("convert")
        .args([&a, &b])
        .arg("--skip-existing")
        .arg("--source-root")
        .arg(&source)
        .arg("--output-dir")
        .arg(&out)
        .output()
        .unwrap();
    assert!(result.status.success(), "{}", stderr_of(&result));
    assert_eq!(std::fs::read(out.join("y1/r.parquet")).unwrap(), b"keep");
    assert!(out.join("y2/r.parquet").is_file());
}

#[test]
fn sheet_fan_out_lands_in_the_mirrored_folder() {
    let dir = tempfile::tempdir().unwrap();
    let source = nested(dir.path(), "source");
    let folder = nested(&source, "wb");
    let path = folder.join("book.xlsx");
    let mut workbook = Workbook::new();
    for name in ["one", "two"] {
        let sheet = workbook.add_worksheet().set_name(name).unwrap();
        sheet.write_string(0, 0, "id").unwrap();
        sheet.write_number(1, 0, 1.0).unwrap();
    }
    workbook.save(&path).unwrap();
    let out = dir.path().join("out");
    let result = iqleb()
        .arg("convert")
        .arg(&path)
        .args(["--sheet", "all", "--to", "csv", "--source-root"])
        .arg(&source)
        .arg("--output-dir")
        .arg(&out)
        .output()
        .unwrap();
    assert!(result.status.success(), "{}", stderr_of(&result));
    assert!(out.join("wb/book-one.csv").is_file());
    assert!(out.join("wb/book-two.csv").is_file());
}

#[cfg(unix)]
#[test]
fn links_leading_outside_either_root_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let source = nested(dir.path(), "source");
    let secret = write_file(&nested(dir.path(), "secret"), "s.csv", CSV);
    std::os::unix::fs::symlink(&secret, source.join("link.csv")).unwrap();
    let out = dir.path().join("out");
    let result = mirrored_run(&source.join("link.csv"), &source, &out);
    assert!(!result.status.success());
    assert!(!out.join("link.parquet").exists());
    assert!(!out.join("s.parquet").exists());

    write_file(&source, "ok.csv", CSV);
    let escape = nested(dir.path(), "escape");
    std::fs::create_dir_all(&out).unwrap();
    std::os::unix::fs::symlink(&escape, out.join("ok")).unwrap();
    let nested_input = write_file(&nested(&source, "ok"), "n.csv", CSV);
    let result = mirrored_run(&nested_input, &source, &out);
    assert!(!result.status.success());
    assert!(stderr_of(&result).contains("resolves outside --output-dir"));
    assert_eq!(std::fs::read_dir(&escape).unwrap().count(), 0);
}

fn mirrored_run(input: &Path, source: &Path, out: &Path) -> std::process::Output {
    iqleb()
        .arg("convert")
        .arg(input)
        .arg("--source-root")
        .arg(source)
        .arg("--output-dir")
        .arg(out)
        .output()
        .unwrap()
}

#[cfg(unix)]
#[test]
fn a_link_leading_outside_is_refused_before_any_folder_is_created() {
    let dir = tempfile::tempdir().unwrap();
    let source = nested(dir.path(), "src");
    let input = write_file(&nested(&source, "deep/er2"), "ok2.csv", CSV);
    let elsewhere = nested(dir.path(), "elsewhere");
    let out = nested(dir.path(), "pre3");
    std::os::unix::fs::symlink("../elsewhere", out.join("deep")).unwrap();
    let result = mirrored_run(&input, &source, &out);
    assert!(!result.status.success());
    assert!(stderr_of(&result).contains("resolves outside --output-dir"));
    assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn a_link_staying_inside_the_output_dir_keeps_working() {
    let dir = tempfile::tempdir().unwrap();
    let source = nested(dir.path(), "src");
    let input = write_file(&nested(&source, "deep/er2"), "ok.csv", CSV);
    let out = nested(dir.path(), "out");
    let real = nested(&out, "real");
    std::os::unix::fs::symlink("real", out.join("deep")).unwrap();
    let result = mirrored_run(&input, &source, &out);
    assert!(result.status.success(), "{}", stderr_of(&result));
    assert!(real.join("er2/ok.parquet").exists());
}

#[cfg(unix)]
#[test]
fn a_dangling_link_is_refused_and_creates_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let source = nested(dir.path(), "src");
    let input = write_file(&nested(&source, "deep/er2"), "ok.csv", CSV);
    let out = nested(dir.path(), "out");
    let missing = dir.path().join("missing");
    std::os::unix::fs::symlink(&missing, out.join("deep")).unwrap();
    let result = mirrored_run(&input, &source, &out);
    assert!(!result.status.success());
    assert!(!missing.exists());
}

#[cfg(unix)]
#[test]
fn a_regular_file_in_the_mirrored_path_is_refused_and_creates_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let source = nested(dir.path(), "src");
    let input = write_file(&nested(&source, "deep/er2"), "ok.csv", CSV);
    let out = nested(dir.path(), "out");
    std::fs::write(out.join("deep"), "x").unwrap();
    let result = mirrored_run(&input, &source, &out);
    assert!(!result.status.success());
    assert_eq!(std::fs::read(out.join("deep")).unwrap(), b"x");
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 1);
}

#[cfg(unix)]
#[test]
fn parallel_jobs_create_sibling_folders_under_one_new_parent() {
    let dir = tempfile::tempdir().unwrap();
    let source = nested(dir.path(), "src");
    let out = dir.path().join("out");
    for index in 0..16 {
        write_file(&nested(&source, &format!("new/s{index}")), "f.csv", CSV);
    }
    let result = iqleb()
        .arg("convert")
        .arg(source.join("new/s*/f.csv"))
        .arg("--source-root")
        .arg(&source)
        .arg("--output-dir")
        .arg(&out)
        .args(["--jobs", "4"])
        .output()
        .unwrap();
    assert!(result.status.success(), "{}", stderr_of(&result));
    for index in 0..16 {
        assert!(out.join(format!("new/s{index}/f.parquet")).exists());
    }
}
