#[test]
fn every_test_file_is_a_module_of_integration_rs() {
    let integration = include_str!("integration.rs");
    let unregistered: Vec<String> =
        std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/tests"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| {
                name.ends_with(".rs")
                    && name != "integration.rs"
                    && !integration.contains(&format!("#[path = \"{name}\"]"))
            })
            .collect();
    assert!(
        unregistered.is_empty(),
        "integration.rs does not declare {unregistered:?}"
    );
}
