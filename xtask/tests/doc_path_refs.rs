use std::process::Command;

use crate::common::repo_root;

const ILLUSTRATIVE: &str = include_str!("../../scripts/ci/illustrative-doc-paths.txt");

fn tracked_files() -> Vec<String> {
    let output = Command::new("git")
        .args(["ls-files", "-z"])
        .current_dir(repo_root())
        .output()
        .unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout)
        .unwrap()
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_string)
        .collect()
}

fn doc_mentions(text: &str) -> Vec<String> {
    let mut mentions = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("docs/") {
        let tail = &rest[start..];
        let len = tail
            .find(|c: char| !(c.is_ascii_alphanumeric() || "_./-".contains(c)))
            .unwrap_or(tail.len());
        let token = tail[..len].trim_end_matches('.');
        if token.ends_with(".md") {
            mentions.push(token.to_string());
        }
        rest = &tail[5..];
    }
    mentions
}

fn scanned_files() -> impl Iterator<Item = (String, String)> {
    tracked_files().into_iter().filter_map(|path| {
        let skip = path.ends_with(".md")
            || path.starts_with("docs/")
            || path.starts_with("scripts/ci/fixtures/")
            || (path.starts_with("scripts/ci/") && path.ends_with(".test.mjs"));
        if skip {
            return None;
        }
        let text = std::fs::read_to_string(repo_root().join(&path)).ok()?;
        Some((path, text))
    })
}

#[test]
fn every_doc_path_named_outside_markdown_exists() {
    let missing: Vec<String> = scanned_files()
        .flat_map(|(path, text)| {
            doc_mentions(&text)
                .into_iter()
                .filter(|mention| {
                    !ILLUSTRATIVE.lines().any(|path| path == mention.as_str())
                        && !repo_root().join(mention).is_file()
                })
                .map(move |mention| format!("{path}: {mention}"))
        })
        .collect();
    assert!(
        missing.is_empty(),
        "document paths that do not exist: {missing:#?}"
    );
}
