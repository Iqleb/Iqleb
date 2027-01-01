use std::path::Path;
use std::process::{Command, Output, Stdio};

use crate::common::stdout;

fn doc(items: &[u32], format_version: u32) -> String {
    let function = |id: u32, name: &str| {
        format!(
            r#""{id}":{{"id":{id},"crate_id":0,"name":"{name}","visibility":"public","attrs":[],"inner":{{"function":{{"sig":{{"inputs":[],"output":null}}}}}}}}"#
        )
    };
    let list: Vec<String> = items.iter().map(u32::to_string).collect();
    format!(
        r#"{{"root":0,"format_version":{format_version},"paths":{{}},"index":{{"0":{{"id":0,"crate_id":0,"name":"iqleb_core","visibility":"public","attrs":[],"inner":{{"module":{{"items":[{}]}}}}}},{},{},{}}}}}"#,
        list.join(","),
        function(1, "convert"),
        function(2, "helper"),
        function(3, "added"),
    )
}

const LIST: &str = "# rustdoc JSON format_version 57, rustc 9.9.9\n\
path\tkind\ttag\tdoc-hidden\tcfg\tsource\tmembers\ttraits\n\
iqleb_core::convert\tfunction\tkeep\t-\t-\tdefined\t-\t-\n\
iqleb_core::helper\tfunction\tunstable\t-\t-\tdefined\t-\t-\n";

fn api_surface(dir: &Path, full: &str, preview: &str) -> Output {
    std::fs::write(dir.join("full.json"), full).unwrap();
    std::fs::write(dir.join("preview.json"), preview).unwrap();
    std::fs::write(dir.join("list.tsv"), LIST).unwrap();
    Command::new(env!("CARGO_BIN_EXE_xtask"))
        .env("CARGO_MANIFEST_DIR", env!("CARGO_MANIFEST_DIR"))
        .arg("api-surface")
        .arg("--json")
        .arg(dir.join("full.json"))
        .arg("--preview-json")
        .arg(dir.join("preview.json"))
        .arg("--list")
        .arg(dir.join("list.tsv"))
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

#[test]
fn a_surface_that_matches_the_list_passes() {
    let dir = tempfile::tempdir().unwrap();
    let output = api_surface(dir.path(), &doc(&[1, 2], 57), &doc(&[1], 57));
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        stdout(&output).contains("api-surface: ok (2 paths, 1 with default features)"),
        "{}",
        stdout(&output)
    );
    assert!(!stdout(&output).contains("SKIP"));
}

#[test]
fn a_new_public_path_fails_until_the_list_is_regenerated() {
    let dir = tempfile::tempdir().unwrap();
    let output = api_surface(dir.path(), &doc(&[1, 2, 3], 57), &doc(&[1], 57));
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stdout(&output).contains("+ iqleb_core::added\tfunction\tuntagged"),
        "{}",
        stdout(&output)
    );
    assert!(String::from_utf8_lossy(&output.stderr).contains("library-api-review.md"));
}

#[test]
fn a_gated_path_that_the_default_build_reaches_fails() {
    let dir = tempfile::tempdir().unwrap();
    let output = api_surface(dir.path(), &doc(&[1, 2], 57), &doc(&[1, 2], 57));
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stdout(&output).contains(
            "+ iqleb_core::helper is reachable with default features and is not tagged keep"
        ),
        "{}",
        stdout(&output)
    );
}

#[test]
fn a_list_made_with_another_format_version_is_a_visible_skip() {
    let dir = tempfile::tempdir().unwrap();
    let output = api_surface(dir.path(), &doc(&[1, 2], 58), &doc(&[1], 58));
    assert_eq!(output.status.code(), Some(0));
    let printed = stdout(&output);
    assert!(printed.contains("SKIP api-surface - "), "{printed}");
    assert!(
        printed.contains("another rustdoc JSON format_version"),
        "{printed}"
    );
    assert!(!printed.contains("api-surface: ok"), "{printed}");
}

#[test]
fn the_usage_texts_name_the_skip_line_and_the_frontend_commands() {
    let help = |subcommand: &str| {
        let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
            .args([subcommand, "--help"])
            .stdin(Stdio::null())
            .output()
            .unwrap();
        stdout(&output)
    };
    assert!(help("api-surface").contains("SKIP api-surface - <reason> and exits 0"));
    assert!(help("preflight").contains("frontend (pnpm test + pnpm\n  build)"));
}

#[cfg(unix)]
mod with_a_stub_cargo {
    use super::*;
    use crate::common::git::git;
    use crate::common::{preflight_steps, write_executable};

    const STUB: &str = r#"#!/bin/sh
echo "RUSTC_BOOTSTRAP=${RUSTC_BOOTSTRAP:-} RUSTDOCFLAGS=${RUSTDOCFLAGS:-} $*" >> "$STUB_ROOT/cargo-log"
case "$STUB_MODE" in
  offline) echo 'error: failed to download from `https://index.crates.io/`' >&2; exit 101 ;;
  broken) echo 'error[E0425]: cannot find value `missing` in this scope' >&2; exit 101 ;;
esac
[ "$1" = rustdoc ] || exit 0
dir=
prev=
doc=preview.json
for arg in "$@"; do
  [ "$prev" = --target-dir ] && dir=$arg
  [ "$arg" = unstable-api ] && doc=full.json
  prev=$arg
done
mkdir -p "$dir/doc" && cp "$STUB_ROOT/$doc" "$dir/doc/iqleb_core.json"
"#;

    fn checkout() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        let path = root.path();
        let here = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        for dir in ["xtask", "scripts", "docs/architecture", "stub-bin"] {
            std::fs::create_dir_all(path.join(dir)).unwrap();
        }
        std::fs::copy(
            here.join("scripts/api-surface.mjs"),
            path.join("scripts/api-surface.mjs"),
        )
        .unwrap();
        std::fs::write(path.join("docs/architecture/library-api-surface.tsv"), LIST).unwrap();
        std::fs::write(path.join("full.json"), doc(&[1, 2], 57)).unwrap();
        std::fs::write(path.join("preview.json"), doc(&[1], 57)).unwrap();
        write_executable(&path.join("stub-bin/cargo"), STUB);
        git(path, &["init", "-q", "-b", "main"]);
        git(path, &["add", "."]);
        git(path, &["commit", "-q", "-m", "seed"]);
        root
    }

    fn xtask(root: &Path, mode: &str, args: &[&str]) -> Output {
        let path = format!(
            "{}:{}",
            root.join("stub-bin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        Command::new(env!("CARGO_BIN_EXE_xtask"))
            .current_dir(root)
            .env("CARGO_MANIFEST_DIR", root.join("xtask"))
            .env("CARGO_TARGET_DIR", "stub-target")
            .env("PATH", path)
            .env("STUB_ROOT", root)
            .env("STUB_MODE", mode)
            .env("IQLEB_PREFLIGHT_MIN_FREE_GIB", "0")
            .env_remove("IQLEB_STAGED_INDEX")
            .env_remove("RUSTDOCFLAGS")
            .env_remove("RUSTC_BOOTSTRAP")
            .args(args)
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    fn cargo_log(root: &Path) -> Vec<String> {
        std::fs::read_to_string(root.join("cargo-log"))
            .unwrap_or_default()
            .lines()
            .map(String::from)
            .collect()
    }

    fn preflight_only(root: &Path, mode: &str, step: &str) -> Output {
        let steps = preflight_steps("FULL_STEPS");
        let mut args = vec!["preflight", "--profile", "full"];
        for name in steps.iter().filter(|name| *name != step) {
            args.extend(["--skip", name.as_str()]);
        }
        xtask(root, mode, &args)
    }

    #[test]
    fn it_builds_both_surfaces_and_compares_them_with_the_list() {
        let root = checkout();
        let output = xtask(root.path(), "ok", &["api-surface"]);
        assert_eq!(
            output.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            stdout(&output).contains("api-surface: ok (2 paths, 1 with default features)"),
            "{}",
            stdout(&output)
        );
        let log = cargo_log(root.path());
        assert_eq!(log.len(), 2, "{log:?}");
        assert!(log
            .iter()
            .all(|line| line.starts_with("RUSTC_BOOTSTRAP=1 ")));
        assert!(log
            .iter()
            .all(|line| line.contains(" rustdoc --locked -p iqleb-core --lib ")));
        assert!(log
            .iter()
            .all(|line| line.ends_with("--document-hidden-items")));
        assert!(log[0].contains("--features unstable-api"), "{log:?}");
        assert!(!log[1].contains("--features"), "{log:?}");
        assert!(root
            .path()
            .join("stub-target/api-surface/full.json")
            .is_file());
        assert!(root
            .path()
            .join("stub-target/api-surface/preview.json")
            .is_file());
    }

    #[test]
    fn a_build_without_a_registry_cache_is_a_skip_and_a_compile_error_is_a_failure() {
        let root = checkout();
        let offline = xtask(root.path(), "offline", &["api-surface"]);
        assert_eq!(offline.status.code(), Some(0));
        assert!(
            stdout(&offline).contains("SKIP api-surface - no registry cache offline"),
            "{}",
            stdout(&offline)
        );

        let broken = xtask(root.path(), "broken", &["api-surface"]);
        assert_eq!(broken.status.code(), Some(1));
        assert!(!stdout(&broken).contains("SKIP"), "{}", stdout(&broken));
        assert!(
            String::from_utf8_lossy(&broken.stderr).contains("cargo rustdoc failed"),
            "{}",
            String::from_utf8_lossy(&broken.stderr)
        );
    }

    #[test]
    fn the_preflight_step_passes_fails_and_shows_a_skip_in_the_summary() {
        let root = checkout();
        std::fs::write(root.path().join("unrelated.rs"), "").unwrap();
        let untouched = preflight_only(root.path(), "ok", "api-surface");
        assert!(
            stdout(&untouched).contains("\nSKIP  api-surface  — only paths that cannot affect"),
            "{}",
            stdout(&untouched)
        );
        std::fs::create_dir_all(root.path().join("core/src")).unwrap();
        std::fs::write(root.path().join("core/src/lib.rs"), "").unwrap();
        let passed = preflight_only(root.path(), "ok", "api-surface");
        assert_eq!(
            passed.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&passed.stderr)
        );
        assert!(
            stdout(&passed).contains("\nPASS  api-surface  ("),
            "{}",
            stdout(&passed)
        );
        assert!(
            stdout(&passed).contains("(--skip test)"),
            "{}",
            stdout(&passed)
        );

        let skipped = preflight_only(root.path(), "offline", "api-surface");
        assert!(
            stdout(&skipped).contains("\nSKIP  api-surface  — no registry cache offline\n"),
            "{}",
            stdout(&skipped)
        );

        let failed = preflight_only(root.path(), "broken", "api-surface");
        assert_eq!(failed.status.code(), Some(1));
        assert!(
            stdout(&failed).contains("\nFAIL  api-surface\n"),
            "{}",
            stdout(&failed)
        );
    }

    #[test]
    fn clippy_features_lints_the_feature_build_then_the_default_build_then_its_docs() {
        let root = checkout();
        let output = preflight_only(root.path(), "ok", "clippy-features");
        assert!(
            stdout(&output).contains("\nPASS  clippy-features  ("),
            "{}",
            stdout(&output)
        );
        let log: Vec<String> = cargo_log(root.path())
            .into_iter()
            .filter(|line| line.contains(" clippy ") || line.contains(" doc "))
            .collect();
        assert_eq!(log.len(), 3, "{log:?}");
        assert!(
            log[0].contains("--features iqleb/ts-export,iqleb-core/fuzzing"),
            "{log:?}"
        );
        assert!(
            log[1].contains(" clippy -p iqleb-core --lib --locked "),
            "{log:?}"
        );
        assert!(!log[1].contains("--features"), "{log:?}");
        assert!(
            log[2].starts_with(
                "RUSTC_BOOTSTRAP= RUSTDOCFLAGS=-D warnings doc -p iqleb-core --no-deps"
            ),
            "{log:?}"
        );
    }
}
