use iqleb_core::font::{read_collection, read_font, FontLimits};

use super::support::*;

const REAL_FIXTURES: [(&str, &str); 4] = [
    ("font_latin_eot", "latin.eot"),
    ("font_cjk-pair_ttc", "cjk-pair.ttc"),
    ("font_cff-pair_otc", "cff-pair.otc"),
    ("font_mixed_ttc", "mixed.ttc"),
];

fn pinned() -> Vec<(&'static str, Vec<u8>)> {
    let mut size_lie = fixture("latin.eot");
    size_lie[0..4].copy_from_slice(&1_u32.to_le_bytes());
    let mut members = collection(&[SINGLE, OTHER]);
    set_u32(&mut members, 8, u32::MAX);
    let mut shared = collection(&[SINGLE, OTHER]);
    let first = get_u32(&shared, 12);
    set_u32(&mut shared, 16, first);
    let mut inside_header = collection(&[SINGLE, OTHER]);
    set_u32(&mut inside_header, 12, 8);
    vec![
        ("hostile_eot_mtx", fixture("latin-mtx.eot")),
        ("hostile_eot_size_lie", size_lie),
        ("hostile_ttc_members_beyond_limit", members),
        ("hostile_ttc_shared_directory", shared),
        ("hostile_ttc_directory_in_header", inside_header),
    ]
}

fn accepted(bytes: &[u8]) -> bool {
    let limits = FontLimits::default();
    read_font(bytes, &limits).is_ok() || read_collection(bytes, &limits).is_ok()
}

#[test]
fn the_committed_container_seeds_are_the_ones_the_builders_make() {
    for (name, bytes) in pinned() {
        let committed =
            std::fs::read(corpus().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(committed == bytes, "{name} differs from its builder");
    }
}

#[test]
fn no_pinned_container_seed_is_accepted() {
    for (name, bytes) in pinned() {
        assert!(!accepted(&bytes), "{name}");
    }
}

#[test]
fn the_real_container_fixtures_are_seeds_too() {
    for (seed, name) in REAL_FIXTURES {
        let committed =
            std::fs::read(corpus().join(seed)).unwrap_or_else(|e| panic!("{seed}: {e}"));
        assert!(committed == fixture(name), "{seed}");
    }
}

#[test]
#[ignore = "writes the container seeds into fuzz/corpus/font_decode"]
fn regenerate_container_seeds() {
    for (name, bytes) in pinned() {
        std::fs::write(corpus().join(name), bytes).unwrap();
    }
    for (seed, name) in REAL_FIXTURES {
        std::fs::write(corpus().join(seed), fixture(name)).unwrap();
    }
}
