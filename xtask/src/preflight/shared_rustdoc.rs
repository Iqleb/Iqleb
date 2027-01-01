use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::cargo_step::Cargo;
use crate::api_surface::{check, unbuildable, Verdict, LIST, STEP};

const WRAPPER: &str = "#!/bin/sh\nRUSTC_BOOTSTRAP=1 exec \"${IQLEB_RUSTDOC:-rustdoc}\" \"$@\"\n";
const FEATURE_SETS: [(&[&str], &str); 2] = [
    (&["--features", "unstable-api"], "full.json"),
    (&[], "preview.json"),
];

pub(super) fn run(cargo: Cargo) -> Result<Verdict, String> {
    let list = cargo.repo_root.join(LIST);
    if cfg!(windows) {
        return check(cargo.repo_root, None, &list);
    }
    let built = match build(cargo)? {
        Ok(built) => built,
        Err(reason) => return Ok(Verdict::Skip(reason)),
    };
    check(cargo.repo_root, Some(built), &list)
}

fn write_wrapper(dir: &Path) -> Result<PathBuf, String> {
    let wrapper = dir.join("rustdoc.sh");
    let failed = |e: std::io::Error| format!("writing {}: {e}", wrapper.display());
    std::fs::create_dir_all(dir).map_err(failed)?;
    std::fs::write(&wrapper, WRAPPER).map_err(failed)?;
    let status = Command::new("chmod")
        .arg("755")
        .arg(&wrapper)
        .stdin(Stdio::null())
        .status()
        .map_err(failed)?;
    super::exec::exit_result("chmod", &["755"], status)?;
    Ok(wrapper)
}

fn args<'a>(features: &[&'a str], target_dir: &'a str) -> Vec<&'a str> {
    [
        &["rustdoc", "--locked", "-p", "iqleb-core", "--lib"],
        features,
        &[
            "--target-dir",
            target_dir,
            "--",
            "-Z",
            "unstable-options",
            "--output-format",
            "json",
            "--document-hidden-items",
        ],
    ]
    .concat()
}

fn build(cargo: Cargo) -> Result<Result<(PathBuf, PathBuf), String>, String> {
    let dir = cargo.target_dir.join(STEP);
    let target_dir = cargo.target_dir.to_string_lossy();
    let wrapper = write_wrapper(&dir)?;
    let pages = cargo.target_dir.join("doc").join("iqleb_core");
    let made = pages.with_extension("json");
    for (features, name) in FEATURE_SETS {
        remove(std::fs::remove_dir_all(&pages))?;
        remove(std::fs::remove_file(&made))?;
        let args = args(features, &target_dir);
        let mut command = cargo.check(&args);
        command.env("RUSTDOC", &wrapper);
        if let Some(rustdoc) = std::env::var_os("RUSTDOC") {
            command.env("IQLEB_RUSTDOC", rustdoc);
        }
        let output = command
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
        std::fs::copy(&made, dir.join(name))
            .map_err(|e| format!("copying {}: {e}", made.display()))?;
    }
    Ok(Ok((dir.join("full.json"), dir.join("preview.json"))))
}

fn remove(removed: std::io::Result<()>) -> Result<(), String> {
    match removed {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("removing the earlier documentation: {e}"))
        }
        _ => Ok(()),
    }
}
