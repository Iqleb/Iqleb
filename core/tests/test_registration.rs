const REGISTRY_FILES: [&str; 8] = [
    "integration.rs",
    "integration_archives.rs",
    "integration_columnar.rs",
    "integration_documents.rs",
    "integration_markup.rs",
    "integration_media.rs",
    "integration_spreadsheets.rs",
    "integration_text.rs",
];

fn registries() -> Vec<String> {
    REGISTRY_FILES
        .iter()
        .map(|name| {
            std::fs::read_to_string(format!("{}/tests/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
        })
        .collect()
}

#[test]
fn every_test_file_is_a_module_of_an_integration_registry_or_a_test_target() {
    let registries = registries();
    let manifest = include_str!("../Cargo.toml");
    let unregistered: Vec<String> =
        std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/tests"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| {
                name.ends_with(".rs")
                    && !registries
                        .iter()
                        .any(|registry| registry.contains(&format!("#[path = \"{name}\"]")))
                    && !manifest.contains(&format!("path = \"tests/{name}\""))
            })
            .collect();
    assert!(
        unregistered.is_empty(),
        "no integration registry or [[test]] target in Cargo.toml declares {unregistered:?}"
    );
}

#[test]
fn no_module_is_registered_in_two_integration_registries() {
    let registries = registries();
    let mut seen = std::collections::BTreeMap::new();
    let mut twice = Vec::new();
    for (index, registry) in registries.iter().enumerate() {
        for line in registry
            .lines()
            .filter(|line| line.starts_with("mod ") && *line != "mod common;")
        {
            if seen.insert(line, index).is_some_and(|first| first != index) {
                twice.push(line.to_string());
            }
        }
    }
    assert!(twice.is_empty(), "registered in two registries: {twice:?}");
}
