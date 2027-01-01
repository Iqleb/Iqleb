use super::*;

#[test]
fn agent_config_check_holds_on_the_real_tree() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let failures = check_all(repo_root).unwrap();
    assert!(failures.is_empty(), "{failures:#?}");
}
