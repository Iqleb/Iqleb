use std::path::Path;

fn manifest(relative: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    std::fs::read_to_string(root.join(relative)).unwrap()
}

fn quoted_after<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let rest = &line[line.find(key)? + key.len()..];
    let rest = &rest[rest.find('"')? + 1..];
    Some(&rest[..rest.find('"')?])
}

fn workspace_version(root: &str) -> String {
    root.lines()
        .skip_while(|line| line.trim() != "[workspace.package]")
        .find_map(|line| {
            line.starts_with("version")
                .then(|| quoted_after(line, "version"))?
        })
        .expect("the root Cargo.toml has a workspace version")
        .to_string()
}

#[test]
fn every_workspace_path_dependency_names_the_exact_workspace_version() {
    let root = manifest("Cargo.toml");
    let expected = format!("={}", workspace_version(&root));
    let mut checked = 0;
    for (file, text) in [
        ("Cargo.toml", root.clone()),
        ("xtask/Cargo.toml", manifest("xtask/Cargo.toml")),
    ] {
        for line in text
            .lines()
            .filter(|line| line.starts_with("iqleb-") && line.contains("path = "))
        {
            assert_eq!(
                quoted_after(line, "version = "),
                Some(expected.as_str()),
                "{file}: {line}"
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 7);
}

#[test]
fn the_self_dev_dependency_of_iqleb_core_has_no_version() {
    let core = manifest("core/Cargo.toml");
    let line = core
        .lines()
        .find(|line| line.starts_with("iqleb-core = "))
        .expect("core/Cargo.toml has the self dev-dependency");
    assert!(line.contains("path = \".\""), "{line}");
    assert!(!line.contains("version"), "{line}");
    assert!(!line.contains("workspace"), "{line}");
}

#[test]
fn only_the_library_crates_and_the_cli_can_be_published() {
    for (file, private) in [
        ("core-formats/Cargo.toml", false),
        ("iqleb-image/Cargo.toml", false),
        ("core/Cargo.toml", false),
        ("addons/Cargo.toml", false),
        ("addon-runner/Cargo.toml", false),
        ("addon-author/Cargo.toml", true),
        ("cli/Cargo.toml", false),
        ("src-tauri/Cargo.toml", true),
        ("src-tauri/shell-ext/Cargo.toml", true),
        ("xtask/Cargo.toml", true),
        ("bench/Cargo.toml", true),
    ] {
        let found = manifest(file)
            .lines()
            .any(|line| line.trim() == "publish = false");
        assert_eq!(found, private, "{file}");
    }
}
