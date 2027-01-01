use super::sevenz_hostile::run_bounded;

#[test]
fn every_committed_seed_ends_cleanly() {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fuzz")
        .join("corpus")
        .join("archive_sevenz");
    let scratch = tempfile::tempdir().unwrap();
    let mut replayed = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let copy = scratch.path().join("seed.7z");
        std::fs::copy(&path, &copy).unwrap();
        let _ = run_bounded(&copy);
        replayed += 1;
    }
    assert!(replayed >= 8, "only {replayed} seeds in {}", dir.display());
}

#[test]
fn the_well_formed_seeds_repack() {
    let scratch = tempfile::tempdir().unwrap();
    let copy = scratch.path().join("seed.7z");
    let seed = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fuzz")
        .join("corpus")
        .join("archive_sevenz")
        .join("solid");
    std::fs::copy(seed, &copy).unwrap();
    run_bounded(&copy).unwrap();
}
