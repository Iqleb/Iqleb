use crate::common::{convert_in as convert, write_file};
use std::path::Path;

const GOOD: &str = "a,b\n1,2\n";
const BAD: &str = "a,b\n1,2,3\n";

fn tree(root: &Path) -> Vec<String> {
    fn walk(dir: &Path, root: &Path, found: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            found.push(
                path.strip_prefix(root)
                    .unwrap()
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/"),
            );
            if path.is_dir() {
                walk(&path, root, found);
            }
        }
    }
    let mut found = Vec::new();
    walk(root, root, &mut found);
    found.sort();
    found
}

fn nested(root: &Path, rel: &str, name: &str, content: &str) {
    let dir = root.join(rel);
    std::fs::create_dir_all(&dir).unwrap();
    write_file(&dir, name, content);
}

fn mirror_into_pre(root: &Path, args: &[&str]) -> std::process::Output {
    const FLAGS: [&str; 4] = ["--output-dir", "pre", "--source-root", "src"];
    convert(root, &[args, &FLAGS].concat())
}

#[test]
fn parent_component_output_dir_with_failing_input_leaves_nothing() {
    for output_dir in ["new/../x", "a/b/../c/d", "./new", "new/", "p/q/../../r"] {
        let dir = tempfile::tempdir().unwrap();
        write_file(dir.path(), "bad.csv", BAD);
        let output = convert(dir.path(), &["bad.csv", "--output-dir", output_dir]);
        assert_eq!(output.status.code(), Some(1), "{output_dir}");
        assert_eq!(tree(dir.path()), ["bad.csv"], "{output_dir}");
    }
}

#[test]
fn absolute_new_output_dir_with_failing_input_leaves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "bad.csv", BAD);
    let output_dir = dir.path().join("abs/new/../deep");
    let output = convert(
        dir.path(),
        &["bad.csv", "--output-dir", output_dir.to_str().unwrap()],
    );
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(tree(dir.path()), ["bad.csv"]);
}

#[test]
fn absolute_new_output_dir_with_good_input_writes_the_output() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "good.csv", GOOD);
    let output_dir = dir.path().join("abs/new");
    let output = convert(
        dir.path(),
        &["good.csv", "--output-dir", output_dir.to_str().unwrap()],
    );
    assert!(output.status.success());
    assert_eq!(
        tree(dir.path()),
        ["abs", "abs/new", "abs/new/good.parquet", "good.csv"]
    );
}

#[test]
fn parent_component_output_dir_keeps_folders_that_existed() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "bad.csv", BAD);
    std::fs::create_dir(dir.path().join("x")).unwrap();
    write_file(&dir.path().join("x"), "keep.txt", "mine");
    let output = convert(dir.path(), &["bad.csv", "--output-dir", "new/../x"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(tree(dir.path()), ["bad.csv", "x", "x/keep.txt"]);
}

#[test]
fn parent_component_output_dir_keeps_outputs_of_a_good_input() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "good.csv", GOOD);
    let output = convert(dir.path(), &["good.csv", "--output-dir", "new/../x"]);
    assert!(output.status.success());
    assert_eq!(tree(dir.path()), ["good.csv", "x", "x/good.parquet"]);
}

#[test]
fn source_root_with_existing_output_dir_removes_folders_of_a_failed_file() {
    let dir = tempfile::tempdir().unwrap();
    nested(dir.path(), "src/deep/er", "bad.csv", BAD);
    std::fs::create_dir(dir.path().join("pre")).unwrap();
    let output = mirror_into_pre(dir.path(), &["src/deep/er/bad.csv"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        tree(dir.path()),
        [
            "pre",
            "src",
            "src/deep",
            "src/deep/er",
            "src/deep/er/bad.csv"
        ]
    );
}

#[test]
fn source_root_keeps_folders_that_received_an_output() {
    let dir = tempfile::tempdir().unwrap();
    nested(dir.path(), "src/deep/er", "bad.csv", BAD);
    nested(dir.path(), "src/ok", "good.csv", GOOD);
    std::fs::create_dir(dir.path().join("pre")).unwrap();
    for jobs in ["1", "4"] {
        let output = mirror_into_pre(
            dir.path(),
            &[
                "src/deep/er/bad.csv",
                "src/ok/good.csv",
                "--jobs",
                jobs,
                "--overwrite",
            ],
        );
        assert_eq!(output.status.code(), Some(1));
        let found = tree(&dir.path().join("pre"));
        assert_eq!(found, ["ok", "ok/good.parquet"], "jobs {jobs}");
    }
}

#[test]
fn source_root_shared_ancestor_stays_when_a_later_file_converts() {
    let dir = tempfile::tempdir().unwrap();
    nested(dir.path(), "src/a", "aaa_bad.csv", BAD);
    write_file(&dir.path().join("src/a"), "zzz_good.csv", GOOD);
    std::fs::create_dir(dir.path().join("pre")).unwrap();
    let output = mirror_into_pre(
        dir.path(),
        &["src/a/aaa_bad.csv", "src/a/zzz_good.csv", "--jobs", "1"],
    );
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(tree(&dir.path().join("pre")), ["a", "a/zzz_good.parquet"]);
}

#[test]
fn source_root_parallel_jobs_sharing_a_new_folder_all_write() {
    for _ in 0..5 {
        let dir = tempfile::tempdir().unwrap();
        let mut args = vec![];
        let mut names = vec![];
        for index in 0..8 {
            nested(dir.path(), "src/shared", &format!("bad{index}.csv"), BAD);
            nested(dir.path(), "src/shared", &format!("good{index}.csv"), GOOD);
            names.push(format!("src/shared/bad{index}.csv"));
            names.push(format!("src/shared/good{index}.csv"));
        }
        std::fs::create_dir(dir.path().join("pre")).unwrap();
        args.extend(names.iter().map(String::as_str));
        args.extend(["--jobs", "4"]);
        let output = mirror_into_pre(dir.path(), &args);
        assert_eq!(output.status.code(), Some(1));
        let found = tree(&dir.path().join("pre"));
        assert_eq!(found.len(), 9, "{found:?}");
        assert!(found.iter().all(|path| !path.contains("bad")), "{found:?}");
    }
}

#[test]
fn source_root_leaves_existing_and_non_empty_folders_alone() {
    let dir = tempfile::tempdir().unwrap();
    nested(dir.path(), "src/deep/er", "bad.csv", BAD);
    nested(dir.path(), "pre/deep", "mine.txt", "keep");
    let output = mirror_into_pre(dir.path(), &["src/deep/er/bad.csv"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(tree(&dir.path().join("pre")), ["deep", "deep/mine.txt"]);
    std::fs::remove_file(dir.path().join("pre/deep/mine.txt")).unwrap();
    let output = mirror_into_pre(dir.path(), &["src/deep/er/bad.csv"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(tree(&dir.path().join("pre")), ["deep"]);
}

#[test]
fn source_root_failure_with_json_leaves_no_folders() {
    let dir = tempfile::tempdir().unwrap();
    nested(dir.path(), "src/deep/er", "bad.csv", BAD);
    std::fs::create_dir(dir.path().join("pre")).unwrap();
    let output = mirror_into_pre(dir.path(), &["src/deep/er/bad.csv", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(tree(&dir.path().join("pre")).is_empty());
}

#[test]
fn source_root_with_skip_existing_keeps_the_folder_of_the_skipped_output() {
    let dir = tempfile::tempdir().unwrap();
    nested(dir.path(), "src/a", "good.csv", GOOD);
    nested(dir.path(), "pre/a", "good.parquet", "old");
    let output = mirror_into_pre(dir.path(), &["src/a/good.csv", "--skip-existing"]);
    assert!(output.status.success());
    assert_eq!(tree(&dir.path().join("pre")), ["a", "a/good.parquet"]);
}

#[test]
fn source_root_parallel_failures_in_sibling_folders_remove_the_shared_parent() {
    for _ in 0..10 {
        let dir = tempfile::tempdir().unwrap();
        let mut names = vec![];
        for folder in ["a/c", "a/d", "a/e", "a/f"] {
            nested(dir.path(), &format!("src/{folder}"), "bad.csv", BAD);
            names.push(format!("src/{folder}/bad.csv"));
        }
        std::fs::create_dir(dir.path().join("pre")).unwrap();
        let mut args: Vec<&str> = names.iter().map(String::as_str).collect();
        args.extend(["--jobs", "4"]);
        let output = mirror_into_pre(dir.path(), &args);
        assert_eq!(output.status.code(), Some(1));
        assert!(tree(&dir.path().join("pre")).is_empty());
    }
}

#[test]
fn an_explicit_output_in_a_missing_folder_is_still_refused_and_creates_nothing() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "good.csv", GOOD);
    let output = convert(dir.path(), &["good.csv", "-o", "missing/good.jsonl"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(tree(dir.path()), ["good.csv"]);
}
