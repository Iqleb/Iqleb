use super::*;

fn staged_skip(paths: &[&str], merging: bool) -> bool {
    let staged: Vec<String> = paths.iter().map(|p| p.to_string()).collect();
    super::fast::registration_skip(&staged, merging).is_some()
}

#[test]
fn staged_paths_that_cannot_change_the_registry_skip_the_step() {
    assert!(staged_skip(&["docs/ci.md", "core/src/lib.rs"], false));
    assert!(staged_skip(
        &["scripts/ci/classify-changes.test.mjs"],
        false
    ));
    assert!(staged_skip(
        &["core/Cargo.lock", "xtask/src/preflight.rs"],
        false
    ));
}

#[test]
fn a_staged_manifest_test_or_classifier_path_runs_the_step() {
    for path in [
        "core/Cargo.toml",
        "core/tests/integration.rs",
        "core/tests/common/mod.rs",
        "cli/Cargo.toml",
        "cli/tests/integration.rs",
        "iqleb-image/Cargo.toml",
        "iqleb-image/tests/apng_interlaced.rs",
        "xtask/Cargo.toml",
        "xtask/tests/pr_evidence.rs",
        "scripts/ci/classify-changes.mjs",
    ] {
        assert!(!staged_skip(&["docs/ci.md", path], false), "{path}");
    }
}

#[test]
fn the_skip_text_names_every_triggering_path() {
    let text = super::fast::registration_skip(&["docs/ci.md".to_string()], false).unwrap();
    for krate in super::diff_skip::REGISTRATION_CRATES {
        for path in [format!("{krate}/Cargo.toml"), format!("{krate}/tests/")] {
            assert!(text.contains(&path), "{path} missing from {text}");
        }
    }
    assert!(text.contains("scripts/ci/classify-changes.mjs"), "{text}");
}

#[test]
fn an_empty_stage_or_a_merge_runs_the_step() {
    assert!(!staged_skip(&[], false));
    assert!(!staged_skip(&["docs/ci.md"], true));
}

#[test]
fn the_name_pattern_selects_a_test_that_exists() {
    let pattern = REGISTRATION_ARGS
        .iter()
        .find_map(|arg| arg.strip_prefix("--test-name-pattern="))
        .unwrap();
    let suite = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../scripts/ci/classify-changes.test.mjs"),
    )
    .unwrap();
    assert!(suite.contains(&format!("test(\"{pattern}")));
    assert!(REGISTRATION_ARGS.contains(&"scripts/ci/classify-changes.test.mjs"));
}
