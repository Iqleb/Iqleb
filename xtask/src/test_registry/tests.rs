use super::*;

fn registry(names: &[&str]) -> String {
    names
        .iter()
        .map(|name| format!("#[path = \"{name}.rs\"]\nmod {name};\n"))
        .collect()
}

fn discovered(paths: &[&str]) -> BTreeSet<String> {
    paths.iter().map(|path| path.to_string()).collect()
}

#[test]
fn a_new_file_joins_the_default_registry_in_sorted_order() {
    let out = regenerate(
        &[registry(&["a", "z"])],
        &discovered(&["a.rs", "m.rs", "z.rs"]),
    )
    .unwrap();
    assert_eq!(out, [registry(&["a", "m", "z"])]);
}

#[test]
fn a_directory_module_is_registered_by_its_mod_file() {
    let out = regenerate(&[String::new()], &discovered(&["d/mod.rs"])).unwrap();
    assert_eq!(out, ["#[path = \"d/mod.rs\"]\nmod d;\n"]);
}

#[test]
fn a_module_held_by_a_lighter_registry_leaves_the_default_one() {
    let out = regenerate(
        &[registry(&["a", "b"]), registry(&["b"])],
        &discovered(&["a.rs", "b.rs"]),
    )
    .unwrap();
    assert_eq!(out, [registry(&["a"]), registry(&["b"])]);
}

#[test]
fn a_module_registered_twice_in_one_registry_is_kept_once() {
    let out = regenerate(&[registry(&["a", "a"])], &discovered(&["a.rs"])).unwrap();
    assert_eq!(out, [registry(&["a"])]);
}

#[test]
fn a_deleted_file_is_dropped() {
    let out = regenerate(&[registry(&["a", "gone"])], &discovered(&["a.rs"])).unwrap();
    assert_eq!(out, [registry(&["a"])]);
}

#[test]
fn common_stays_in_every_registry() {
    let common = "#[path = \"common/mod.rs\"]\nmod common;\n";
    let out = regenerate(
        &[common.to_string(), common.to_string()],
        &discovered(&["common/mod.rs"]),
    )
    .unwrap();
    assert_eq!(out, [common, common]);
}

#[test]
fn attributes_travel_with_their_module() {
    let text = "#[cfg(unix)]\n#[path = \"a.rs\"]\nmod a;\n";
    let out = regenerate(&[text.to_string()], &discovered(&["a.rs"])).unwrap();
    assert_eq!(out, [text]);
}

#[test]
fn regeneration_is_idempotent() {
    let first = regenerate(
        &[registry(&["b", "a"])],
        &discovered(&["a.rs", "b.rs", "c.rs"]),
    )
    .unwrap();
    let second = regenerate(&first, &discovered(&["a.rs", "b.rs", "c.rs"])).unwrap();
    assert_eq!(first, second);
}

#[test]
fn an_unrecognised_line_is_refused() {
    assert!(regenerate(&["use std::fmt;\n".to_string()], &discovered(&[])).is_err());
}

#[test]
fn a_directory_module_missing_from_its_registry_fails_the_check() {
    let tree = tempfile::tempdir().unwrap();
    for group in &GROUPS {
        let dir = tree.path().join(group.dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut manifest = String::new();
        for name in group.registries {
            std::fs::write(dir.join(name), "").unwrap();
            manifest += &format!("[[test]]\npath = \"tests/{name}\"\n");
        }
        std::fs::write(dir.join("../Cargo.toml"), manifest).unwrap();
    }
    sync_in(tree.path(), false).unwrap();
    std::fs::create_dir(tree.path().join("core/tests/d")).unwrap();
    std::fs::write(tree.path().join("core/tests/d/mod.rs"), "").unwrap();

    let error = sync_in(tree.path(), false).unwrap_err();
    assert!(error.contains("core/tests/integration.rs"), "{error}");
    sync_in(tree.path(), true).unwrap();
    sync_in(tree.path(), false).unwrap();
}
