use std::path::{Path, PathBuf};

use iqleb_shell_ext::identity::{APP_EXE_FILE, SHELL_EXT_DLL_FILE, SPARSE_PACKAGE_FILE};

const USAGE: &str = "\
usage: cargo xtask stage-install-dir [--exe <path>] [--dll <path>]
           [--msix <path>] [--out-dir <dir>]

  --exe      Built app binary to stage.
             Default: target/release/iqleb-app.exe
  --dll      Built shell-extension DLL to stage.
             Default: target/release/iqleb_shell_ext.dll
  --msix     Packed sparse package to stage (made by `makeappx pack` from a
             `gen-sparse-package` staging directory).
             Default: target/iqleb-sparse.msix
  --out-dir  Install directory to (re)create.
             Default: target/install-dir";

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let mut exe = PathBuf::from("target/release").join(APP_EXE_FILE);
    let mut dll = PathBuf::from("target/release").join(SHELL_EXT_DLL_FILE);
    let mut msix = PathBuf::from("target").join(SPARSE_PACKAGE_FILE);
    let mut out_dir = PathBuf::from("target/install-dir");

    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let mut value = |name: &str| {
            iter.next()
                .map(PathBuf::from)
                .ok_or_else(|| format!("{name} needs a value\n{USAGE}"))
        };
        match flag.as_str() {
            "--exe" => exe = value("--exe")?,
            "--dll" => dll = value("--dll")?,
            "--msix" => msix = value("--msix")?,
            "--out-dir" => out_dir = value("--out-dir")?,
            other => return Err(format!("unknown flag '{other}'\n{USAGE}")),
        }
    }

    stage(
        &exe,
        &dll,
        &msix,
        &crate::repo_root()?.join("src-tauri/icons"),
        &out_dir,
    )?;
    crate::release_layout::stage_notices(&crate::repo_root()?, &out_dir)?;

    println!("Install directory staged: {}", out_dir.display());
    for name in [APP_EXE_FILE, SHELL_EXT_DLL_FILE, SPARSE_PACKAGE_FILE]
        .into_iter()
        .chain(crate::release_layout::NOTICE_FILES)
    {
        println!("  {name}");
    }
    println!("Register it with:  <out-dir>\\{APP_EXE_FILE} register-context-menu");
    Ok(())
}

fn stage(exe: &Path, dll: &Path, msix: &Path, icons: &Path, out_dir: &Path) -> Result<(), String> {
    let pieces: [(&Path, &str, &str); 3] = [
        (exe, APP_EXE_FILE, "cargo build --release -p iqleb --features iqleb/custom-protocol"),
        (dll, SHELL_EXT_DLL_FILE, "cargo build --release -p iqleb-shell-ext"),
        (
            msix,
            SPARSE_PACKAGE_FILE,
            "cargo xtask gen-sparse-package … then `makeappx pack` (see docs/platform/win11-testing-guide.md)",
        ),
    ];
    for (source, _, hint) in &pieces {
        if !source.is_file() {
            return Err(format!(
                "missing {}: build it with `{hint}`, or point at it explicitly (see --help)",
                source.display()
            ));
        }
    }

    std::fs::create_dir_all(out_dir).map_err(|e| format!("creating {}: {e}", out_dir.display()))?;
    for (source, name, _) in &pieces {
        let to = out_dir.join(name);
        std::fs::copy(source, &to)
            .map_err(|e| format!("copying {} -> {}: {e}", source.display(), to.display()))?;
    }
    let assets_dir = out_dir.join("Assets");
    std::fs::create_dir_all(&assets_dir)
        .map_err(|e| format!("creating {}: {e}", assets_dir.display()))?;
    for asset in crate::ASSETS {
        let (from, to) = (icons.join(asset), assets_dir.join(asset));
        std::fs::copy(&from, &to)
            .map_err(|e| format!("copying {} -> {}: {e}", from.display(), to.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, name.as_bytes()).unwrap();
        path
    }

    #[test]
    fn stage_copies_all_three_under_their_identity_names() {
        let tmp = tempfile::tempdir().unwrap();
        let exe = touch(tmp.path(), "some-built-app.exe");
        let dll = touch(tmp.path(), "some-built-ext.dll");
        let msix = touch(tmp.path(), "some-package.msix");
        let out = tmp.path().join("install");

        stage(&exe, &dll, &msix, &icons(tmp.path()), &out).unwrap();

        for name in [APP_EXE_FILE, SHELL_EXT_DLL_FILE, SPARSE_PACKAGE_FILE] {
            assert!(out.join(name).is_file(), "missing staged {name}");
        }
        for name in crate::ASSETS {
            assert!(out.join("Assets").join(name).is_file(), "missing {name}");
        }
    }

    fn icons(dir: &Path) -> PathBuf {
        let icons = dir.join("icons");
        std::fs::create_dir_all(&icons).unwrap();
        for name in crate::ASSETS {
            touch(&icons, name);
        }
        icons
    }

    #[test]
    fn stage_overwrites_a_previous_staging() {
        let tmp = tempfile::tempdir().unwrap();
        let exe = touch(tmp.path(), "app.exe");
        let dll = touch(tmp.path(), "ext.dll");
        let msix = touch(tmp.path(), "pkg.msix");
        let out = tmp.path().join("install");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join(APP_EXE_FILE), b"stale").unwrap();

        stage(&exe, &dll, &msix, &icons(tmp.path()), &out).unwrap();

        assert_eq!(std::fs::read(out.join(APP_EXE_FILE)).unwrap(), b"app.exe");
    }

    #[test]
    fn a_missing_source_names_the_command_that_builds_it() {
        let tmp = tempfile::tempdir().unwrap();
        let exe = touch(tmp.path(), "app.exe");
        let dll = touch(tmp.path(), "ext.dll");
        let missing = tmp.path().join("absent.msix");
        let out = tmp.path().join("install");

        let err = stage(&exe, &dll, &missing, &icons(tmp.path()), &out).unwrap_err();
        assert!(err.contains("absent.msix"), "{err}");
        assert!(err.contains("makeappx"), "{err}");
        assert!(!out.exists(), "nothing should be staged on failure");
    }

    #[test]
    fn run_rejects_unknown_flags_and_dangling_values() {
        assert!(run(&["--bogus".to_string()])
            .unwrap_err()
            .contains("--bogus"));
        assert!(run(&["--exe".to_string()])
            .unwrap_err()
            .contains("--exe needs a value"));
    }
}
