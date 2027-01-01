use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub(crate) const STEP: &str = "api-surface";
pub(crate) const LIST: &str = "docs/architecture/library-api-surface.tsv";
const SCRIPT: &str = "scripts/api-surface.mjs";
const INPUTS: [&str; 7] = [
    "core/src/",
    "core-formats/src/",
    "iqleb-image/src/",
    "core/Cargo.toml",
    LIST,
    SCRIPT,
    "xtask/src/api_surface",
];
const UNBUILDABLE: [(&str, &str); 5] = [
    ("failed to download", "no registry cache offline"),
    ("nable to update registry", "no registry cache offline"),
    (
        "only accepted on the nightly compiler",
        "this compiler refuses the rustdoc JSON flags",
    ),
    (
        "nrecognized option",
        "this compiler refuses the rustdoc JSON flags",
    ),
    (
        "unknown output format",
        "this compiler refuses the rustdoc JSON flags",
    ),
];
const OTHER_FORMAT: i32 = 3;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    Pass,
    Skip(String),
}

pub(crate) fn touches(path: &str) -> bool {
    INPUTS.iter().any(|input| path.starts_with(input))
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let repo_root = crate::repo_root()?;
    let mut full = None;
    let mut preview = None;
    let mut list = repo_root.join(LIST);
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let mut value = || {
            iter.next()
                .map(PathBuf::from)
                .ok_or_else(|| format!("{flag} needs a value"))
        };
        match flag.as_str() {
            "--json" => full = Some(value()?),
            "--preview-json" => preview = Some(value()?),
            "--list" => list = value()?,
            other => return Err(format!("unknown flag '{other}' for api-surface")),
        }
    }
    let built = match (full, preview) {
        (Some(full), Some(preview)) => Some((full, preview)),
        (None, None) => None,
        _ => return Err("--json and --preview-json go together".to_string()),
    };
    if let Verdict::Skip(reason) = check(&repo_root, built, &list)? {
        println!("SKIP {STEP} - {reason}");
    }
    Ok(())
}

pub(crate) fn check(
    repo_root: &Path,
    built: Option<(PathBuf, PathBuf)>,
    list: &Path,
) -> Result<Verdict, String> {
    let (full, preview) = match built {
        Some(pair) => pair,
        None => match build(repo_root)? {
            Ok(pair) => pair,
            Err(reason) => return Ok(Verdict::Skip(reason)),
        },
    };
    let status = Command::new("node")
        .current_dir(repo_root)
        .arg(repo_root.join(SCRIPT))
        .arg(&full)
        .arg("--check")
        .arg(list)
        .arg("--preview")
        .arg(&preview)
        .stdin(Stdio::null())
        .status()
        .map_err(|e| format!("failed to run node {SCRIPT}: {e}"))?;
    match status.code() {
        Some(0) => Ok(Verdict::Pass),
        Some(OTHER_FORMAT) => Ok(Verdict::Skip(format!(
            "{} was made with another rustdoc JSON format_version",
            list.display()
        ))),
        _ => Err(format!(
            "the public surface of iqleb-core differs from {}; see \
             docs/architecture/library-api-review.md to regenerate and tag it",
            list.display()
        )),
    }
}

fn build(repo_root: &Path) -> Result<Result<(PathBuf, PathBuf), String>, String> {
    let dir = repo_root
        .join(std::env::var_os("CARGO_TARGET_DIR").unwrap_or_else(|| "target".into()))
        .join(STEP);
    let mut copies = Vec::new();
    for (features, name) in [
        (&["--features", "unstable-api"][..], "full.json"),
        (&[][..], "preview.json"),
    ] {
        let output = Command::new("cargo")
            .current_dir(repo_root)
            .env("RUSTC_BOOTSTRAP", "1")
            .args(["rustdoc", "--locked", "-p", "iqleb-core", "--lib"])
            .args(features)
            .arg("--target-dir")
            .arg(&dir)
            .args([
                "--",
                "-Z",
                "unstable-options",
                "--output-format",
                "json",
                "--document-hidden-items",
            ])
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("failed to run cargo rustdoc: {e}"))?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        eprint!("{stderr}");
        if !output.status.success() {
            return match unbuildable(&stderr) {
                Some(reason) => Ok(Err(reason.to_string())),
                None => Err("cargo rustdoc failed for iqleb-core".to_string()),
            };
        }
        let copy = dir.join(name);
        std::fs::copy(dir.join("doc").join("iqleb_core.json"), &copy)
            .map_err(|e| format!("copying the rustdoc JSON to {}: {e}", copy.display()))?;
        copies.push(copy);
    }
    let preview = copies.pop().expect("two builds");
    let full = copies.pop().expect("two builds");
    Ok(Ok((full, preview)))
}

pub(crate) fn unbuildable(stderr: &str) -> Option<&'static str> {
    UNBUILDABLE
        .iter()
        .find(|(marker, _)| stderr.contains(marker))
        .map(|(_, reason)| *reason)
}

#[cfg(test)]
mod tests;
