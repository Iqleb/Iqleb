use super::moved_only_tests::through_git::{diff, moved_repo, options};
use super::other_platform::Gate;
use super::{moved_only_reason, other_platform_gate_for};

fn used(extra: &[&str], toolchain_skip: Option<&str>) -> bool {
    let (dir, proof) = moved_repo();
    let options = options(&proof, extra);
    let gate = other_platform_gate_for(&options, &diff(), Ok(toolchain_skip.map(String::from)));
    moved_only_reason(dir.path(), &options, &diff(), &gate).is_some()
}

#[test]
fn a_runnable_other_platform_keeps_the_moved_only_compile() {
    assert!(used(&[], None));
}

#[test]
fn a_missing_target_or_linker_falls_back_to_the_full_test() {
    assert!(!used(
        &[],
        Some("target x86_64-pc-windows-gnu not installed")
    ));
    assert!(!used(&[], Some("x86_64-w64-mingw32-gcc not on PATH")));
}

#[test]
fn skipping_other_platform_falls_back_to_the_full_test() {
    assert!(!used(&["--skip", "other-platform"], None));
}

#[test]
fn allowing_the_skip_of_other_platform_falls_back_to_the_full_test() {
    let (dir, proof) = moved_repo();
    let options = options(&proof, &["--allow-skip", "other-platform"]);
    let changed = Ok(vec!["a.rs".to_string(), "Cargo.toml".to_string()]);
    let gate = other_platform_gate_for(&options, &changed, Ok(Some("no target".to_string())));
    assert!(matches!(gate, Gate::Skip(_)));
    assert!(moved_only_reason(dir.path(), &options, &diff(), &gate).is_none());
}

#[test]
fn a_failed_other_platform_gate_falls_back_to_the_full_test() {
    let (dir, proof) = moved_repo();
    let options = options(&proof, &[]);
    let gate = Gate::Fail("no target".to_string());
    assert!(moved_only_reason(dir.path(), &options, &diff(), &gate).is_none());
}
