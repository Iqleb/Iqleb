use std::path::{Path, PathBuf};

use crate::archive_routes::tar_with;
use crate::common::{convert_in as convert, stderr_of, write_file};

fn written(dir: &Path, args: &[&str]) -> Vec<u8> {
    let output = convert(dir, args);
    assert!(output.status.success(), "{args:?}: {}", stderr_of(&output));
    let at = args.iter().position(|arg| *arg == "-o").unwrap() + 1;
    let path: PathBuf = dir.join(args[at]);
    let bytes = std::fs::read(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    bytes
}

fn refused(dir: &Path, args: &[&str]) -> String {
    let output = convert(dir, args);
    assert!(!output.status.success(), "{args:?}");
    stderr_of(&output)
}

fn folder() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    tar_with(
        dir.path(),
        "a.tar",
        &[("a.txt", b"alpha"), ("b.txt", b"beta")],
    );
    dir
}

#[test]
fn a_two_part_tar_name_picks_its_format() {
    let dir = folder();
    for (name, to) in [
        ("x.tar.gz", "tar.gz"),
        ("x.tar.zst", "tar.zst"),
        ("x.tar.xz", "tar.xz"),
        ("x.tar.bz2", "tar.bz2"),
        ("x.TAR.GZ", "tar.gz"),
        ("x.tar.zstd", "tar.zst"),
    ] {
        let named = written(dir.path(), &["a.tar", "-o", name]);
        let asked = written(dir.path(), &["a.tar", "--to", to, "-o", name]);
        assert!(named == asked, "{name}");
    }
}

#[test]
fn a_two_part_tar_name_works_like_the_one_part_name() {
    let dir = folder();
    let level = ["a.tar", "--archive-level", "9", "-o"];
    let two = written(dir.path(), &[&level[..], &["x.tar.gz"]].concat());
    let one = written(dir.path(), &[&level[..], &["x.tgz"]].concat());
    assert!(two == one);
    let plan = convert(dir.path(), &["a.tar", "--dry-run", "-o", "x.tar.gz"]);
    assert!(plan.status.success(), "{}", stderr_of(&plan));

    assert!(convert(dir.path(), &["a.tar", "-o", "a.tgz"])
        .status
        .success());
    written(dir.path(), &["a.tgz", "-o", "y.tar.zst"]);
    let again = refused(dir.path(), &["a.tgz", "-o", "y.tar.gz"]);
    assert!(again.contains("the same TAR.GZ archive again"), "{again}");
}

#[test]
fn a_table_is_not_written_to_a_two_part_tar_name() {
    let dir = folder();
    write_file(dir.path(), "d.tsv", "a\n1\n");
    let table = refused(dir.path(), &["d.tsv", "-o", "z.tar.gz"]);
    assert!(table.contains("has a .tar.gz extension"), "{table}");
    assert!(convert(dir.path(), &["d.tsv", "-o", "e.csv.gz"])
        .status
        .success());
    let packed = refused(dir.path(), &["e.csv.gz", "-o", "w.tar.gz"]);
    let one_part = refused(dir.path(), &["e.csv.gz", "-o", "w.tgz"]);
    assert_eq!(packed.replace("tar.gz", "tgz"), one_part);
}

#[test]
fn a_two_part_tar_name_with_nothing_in_front_picks_its_format() {
    let dir = folder();
    for (name, to) in [
        (".tar.gz", "tar.gz"),
        ("tar.gz", "tar.gz"),
        (".TAR.ZST", "tar.zst"),
        ("tar.xz", "tar.xz"),
        (".tar.bz2", "tar.bz2"),
    ] {
        let named = written(dir.path(), &["a.tar", "-o", name]);
        let asked = written(dir.path(), &["a.tar", "--to", to, "-o", "x.bin"]);
        assert!(named == asked, "{name}");
    }
    write_file(dir.path(), "d.tsv", "a\n1\n");
    let table = refused(dir.path(), &["d.tsv", "-o", ".tar.gz"]);
    assert!(table.contains("has a .tar.gz extension"), "{table}");
}

#[test]
fn output_compression_treats_both_spellings_of_a_tar_name_alike() {
    let dir = folder();
    for name in ["x.tar.gz", "x.tgz"] {
        let line = refused(
            dir.path(),
            &["a.tar", "-o", name, "--output-compression", "gzip"],
        );
        assert!(line.contains("only applies to tabular text"), "{line}");
        written(
            dir.path(),
            &["a.tar", "-o", name, "--output-compression", "none"],
        );
    }
}

#[cfg(windows)]
#[test]
fn windows_trailing_dots_and_spaces_keep_a_two_part_tar_name() {
    let dir = folder();
    for name in ["x.tar.gz.", "x.tar.gz "] {
        let named = written(dir.path(), &["a.tar", "-o", name]);
        let plain = written(dir.path(), &["a.tar", "-o", "x.tar.gz"]);
        assert!(named == plain, "{name:?}");
    }
}
