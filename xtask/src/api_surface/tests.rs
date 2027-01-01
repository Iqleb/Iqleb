use super::*;

#[test]
fn only_a_missing_cache_or_a_refused_flag_makes_the_build_a_skip() {
    assert_eq!(
        unbuildable("error: failed to download from `https://index.crates.io/`"),
        Some("no registry cache offline")
    );
    assert_eq!(
        unbuildable("error: failed to get `iqleb-formats` as a dependency of package `iqleb-core`"),
        None
    );
    assert_eq!(
        unbuildable("error: the option `Z` is only accepted on the nightly compiler"),
        Some("this compiler refuses the rustdoc JSON flags")
    );
    assert_eq!(
        unbuildable("error[E0425]: cannot find value `missing` in this scope"),
        None
    );
    assert_eq!(unbuildable(""), None);
}

#[test]
fn the_step_runs_for_the_three_source_trees_and_for_what_the_check_is_made_of() {
    for path in [
        "core/src/lib.rs",
        "core/src/audio/flac.rs",
        "core-formats/src/input_format.rs",
        "iqleb-image/src/lib.rs",
        "core/Cargo.toml",
        "docs/architecture/library-api-surface.tsv",
        "scripts/api-surface.mjs",
        "xtask/src/api_surface.rs",
        "xtask/src/api_surface/tests.rs",
    ] {
        assert!(touches(path), "{path}");
    }
    for path in [
        "core/tests/convert_with.rs",
        "core/fuzz/Cargo.toml",
        "cli/src/lib.rs",
        "src-tauri/src/lib.rs",
        "docs/architecture/library-api-review.md",
        "scripts/api-surface.test.mjs.bak",
        "xtask/src/preflight/full.rs",
        "Cargo.toml",
    ] {
        assert!(!touches(path), "{path}");
    }
}
