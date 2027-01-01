#![cfg(all(feature = "fuzzing", feature = "addons"))]

use std::path::Path;

use iqleb_core::fuzz;

type Entry = fn(&[u8]) -> Result<(), String>;

#[test]
fn every_addon_target_has_seeds_it_accepts_and_seeds_it_refuses() {
    let targets: [(&str, Entry); 3] = [
        ("addon_protocol", fuzz::addon_protocol),
        ("addon_manifest", fuzz::addon_manifest),
        ("addon_output", fuzz::addon_output),
    ];
    for (target, entry) in targets {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("fuzz/corpus")
            .join(target);
        let results: Vec<_> = std::fs::read_dir(folder)
            .unwrap()
            .map(|seed| entry(&std::fs::read(seed.unwrap().path()).unwrap()))
            .collect();
        let accepted = results.iter().filter(|result| result.is_ok()).count();
        assert!(accepted >= 5, "{target} accepts {accepted}");
        assert!(results.len() - accepted >= 5, "{target}");
    }
}
