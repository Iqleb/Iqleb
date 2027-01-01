use super::diff_skip::{diff_skip_reason, PAGE_TEST_READS};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

fn outside_reads(directory_depth: usize, source: &str) -> Vec<String> {
    source
        .match_indices("../")
        .filter(|(at, _)| {
            source[..*at]
                .trim_end_matches("./")
                .ends_with(['"', '\'', '`', '!'])
        })
        .filter_map(|(at, _)| {
            let mut path = &source[at..];
            let mut levels = 0;
            while let Some(rest) = path.strip_prefix("../") {
                path = rest;
                levels += 1;
            }
            let end = path.find(['"', '\'', '`', '*', '?', '{'])?;
            let end = if path[end..].starts_with(['*', '{']) {
                path[..end].rfind('/').map_or(0, |slash| slash + 1)
            } else {
                end
            };
            (levels > directory_depth).then(|| path[..end].to_owned())
        })
        .collect()
}

fn scan(directory: &Path, depth: usize, found: &mut BTreeSet<String>) {
    for entry in std::fs::read_dir(directory).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            scan(&path, depth + 1, found);
        } else if path
            .extension()
            .is_some_and(|ext| ext == "ts" || ext == "tsx")
        {
            found.extend(outside_reads(
                depth,
                &std::fs::read_to_string(&path).unwrap(),
            ));
        }
    }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn page_reads() -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    scan(&root().join("src"), 0, &mut found);
    found
}

fn skips_frontend(path: &str) -> bool {
    diff_skip_reason("frontend", &Ok(vec![path.to_owned()])).is_some()
}

#[test]
fn a_file_that_a_page_test_reads_never_skips_the_page_tests() {
    let reads = page_reads();
    assert!(reads.contains("core/src/rich_content/reasons/"));
    assert!(
        !reads.contains(""),
        "a glob under src/ covers the whole repository; name a directory"
    );
    let skipped: Vec<_> = reads.iter().filter(|path| skips_frontend(path)).collect();
    assert!(
        skipped.is_empty(),
        "a file under src/ reads {skipped:?}; add it to PAGE_TEST_READS in xtask/src/preflight/diff_skip.rs and scripts/ci/classify-changes.mjs"
    );
}

#[test]
fn the_list_names_only_what_a_page_test_reads() {
    let reads = page_reads();
    for listed in PAGE_TEST_READS {
        assert!(reads.contains(*listed), "no file under src/ reads {listed}");
    }
    for other in [
        "core/src/rich_content/reasons.rs",
        "core/src/lib.rs",
        "iqleb-image/src/svg/mod.rs",
        "docs/ci.md",
    ] {
        assert!(skips_frontend(other), "{other}");
    }
}

#[test]
fn the_ci_classifier_has_the_same_list() {
    let output = Command::new("node")
        .current_dir(root())
        .args([
            "--input-type=module",
            "-e",
            "import { PAGE_TEST_READS as reads, classify } from './scripts/ci/classify-changes.mjs'; for (const path of reads) console.log(path, classify([path]).frontend);",
        ])
        .output()
        .unwrap();
    let listed: Vec<_> = PAGE_TEST_READS
        .iter()
        .map(|path| format!("{path} true"))
        .collect();
    assert_eq!(
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .collect::<Vec<_>>(),
        listed
    );
}

#[test]
fn only_a_path_that_leaves_the_page_source_is_an_outside_read() {
    let source = r#"import a from "../../core/src/a.rs?raw"; import b from "../b"; glob(["!../../docs/*.md"]);"#;
    assert_eq!(outside_reads(1, source), ["core/src/a.rs", "docs/"]);
    assert!(outside_reads(2, source).is_empty());
    for (glob, expected) in [
        ("../**/*.rs", ""),
        ("../core{,-formats}/src/*.rs", ""),
        ("../core/src/re*/a.rs", "core/src/"),
        ("./../core/src/a.rs", "core/src/a.rs"),
        ("../core/src/a.rs?raw", "core/src/a.rs"),
    ] {
        assert_eq!(
            outside_reads(0, &format!("\"{glob}\"")),
            [expected],
            "{glob}"
        );
    }
}
