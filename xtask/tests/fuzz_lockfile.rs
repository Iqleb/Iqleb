use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

fn pins(lockfile: &str) -> BTreeMap<String, BTreeSet<String>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(lockfile);
    let text = std::fs::read_to_string(path).unwrap();
    let mut pins: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for block in text.split("[[package]]").skip(1) {
        let field = |key: &str| {
            block
                .lines()
                .find_map(|line| line.strip_prefix(key)?.strip_prefix(" = \""))
                .map(|value| value.trim_end_matches('"').to_string())
                .unwrap_or_default()
        };
        pins.entry(field("name")).or_default().insert(format!(
            "{} {}",
            field("version"),
            field("source")
        ));
    }
    pins
}

#[test]
fn the_fuzz_lockfile_pins_the_workspace_versions() {
    let workspace = pins("Cargo.lock");
    let drifted: Vec<String> = pins("core/fuzz/Cargo.lock")
        .into_iter()
        .filter_map(|(name, fuzz)| {
            let stale: Vec<&String> = fuzz.difference(workspace.get(&name)?).collect();
            (!stale.is_empty()).then(|| format!("{name} {stale:?}"))
        })
        .collect();
    assert!(
        drifted.is_empty(),
        "core/fuzz/Cargo.lock pins {drifted:?}, which Cargo.lock does not; refresh it as core/fuzz/README.md describes"
    );
}
