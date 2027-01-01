use std::path::PathBuf;

use iqleb_core::OutputFormat;

use super::support::*;

fn seeds(target: &str) -> Vec<(String, Vec<u8>)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fuzz/corpus")
        .join(target);
    let mut seeds: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            (
                path.file_name().unwrap().to_string_lossy().into_owned(),
                std::fs::read(path).unwrap(),
            )
        })
        .collect();
    seeds.sort();
    seeds
}

fn check(target: &str, extension_in: &str) {
    let all = seeds(target);
    assert!(all.iter().any(|(name, _)| name.contains("_refused_")));
    assert!(all.iter().any(|(name, _)| name.contains("_converts_")));
    for (name, bytes) in all {
        let outcome = convert_bytes(&bytes, extension_in, OutputFormat::Wav);
        assert_converted_or_refused(&outcome, extension_in, OutputFormat::Wav);
        if name.contains("_refused_") {
            assert!(outcome.result.is_err(), "{name} converted");
        }
        if name.contains("_converts_") {
            assert!(outcome.result.is_ok(), "{name}: {:?}", outcome.result);
        }
    }
}

#[test]
fn the_pinned_caf_seeds_keep_the_verdict_their_names_state() {
    check("caf_decode", "caf");
}

#[test]
fn the_pinned_au_seeds_keep_the_verdict_their_names_state() {
    check("au_decode", "au");
}
