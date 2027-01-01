use super::*;

#[test]
fn touches_manifest_detects_root_and_member_cargo_files() {
    assert!(touches_manifest(["Cargo.lock"].into_iter()));
    assert!(touches_manifest(["Cargo.toml"].into_iter()));
    assert!(touches_manifest(["core/Cargo.toml"].into_iter()));
    assert!(touches_manifest(
        ["src/App.tsx", "core/Cargo.toml"].into_iter()
    ));
}

#[test]
fn touches_manifest_detects_deny_policy() {
    assert!(touches_manifest(["deny.toml"].into_iter()));
    assert!(touches_manifest(["src/App.tsx", "deny.toml"].into_iter()));
    assert!(!touches_manifest(["docs/deny.toml.md"].into_iter()));
}

#[test]
fn touches_mockdata_detects_inputs_and_ignores_other_paths() {
    assert!(touches_mockdata(["tools/mockdata/x.py"].into_iter()));
    assert!(touches_mockdata(["data/test_datasets/a"].into_iter()));
    assert!(!touches_mockdata(["core/src/lib.rs"].into_iter()));
    assert!(!touches_mockdata(["docs/tools/mockdata/x.md"].into_iter()));
    assert!(!touches_mockdata(std::iter::empty()));
}

#[test]
fn touches_manifest_ignores_unrelated_paths() {
    assert!(!touches_manifest(
        ["src/App.tsx", "README.md", "core/src/convert.rs"].into_iter()
    ));
    assert!(!touches_manifest(std::iter::empty()));
}
