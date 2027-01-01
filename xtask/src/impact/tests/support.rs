use std::process::{Command, Stdio};

use super::sources::Sources;
use super::*;

pub(super) type Files<'a> = &'a [(&'a str, &'a str)];

pub(super) fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(dir)
        .args(["-c", "user.name=test", "-c", "user.email=test@example.com"])
        .args(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}");
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn sources(files: Files) -> Sources {
    files
        .iter()
        .map(|(path, text)| (path.to_string(), text.to_string()))
        .collect()
}

pub(super) fn affected_with(
    old: Files,
    new: Files,
    changed: &[&str],
    known: &dyn Fn(&Key) -> bool,
) -> Affected {
    let (old, new) = (sources(old), sources(new));
    let changed: Vec<String> = changed.iter().map(|path| path.to_string()).collect();
    affected(&Index::new(&old), &Index::new(&new), &changed, known)
}

pub(super) fn affected_by(shared: Files, path: &str, old: &str, new: &str) -> Affected {
    let with = |text| [shared, &[(path, text)]].concat();
    affected_with(&with(old), &with(new), &[path], &|_| true)
}

pub(super) fn labels<'k>(keys: impl IntoIterator<Item = &'k Key>) -> Vec<String> {
    keys.into_iter()
        .map(|(path, key)| {
            format!("{path} {key}")
                .replace("|fn ", "")
                .replace("| ", "")
        })
        .collect()
}

#[track_caller]
pub(super) fn assert_functions(affected: &Affected, expected: &[&str]) {
    assert_eq!(labels(&affected.functions), expected);
    assert_eq!(affected.everything, [""; 0]);
}
