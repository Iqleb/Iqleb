use std::path::PathBuf;

use sha2::{Digest, Sha256};

use super::super::map::TestMap;
use super::super::store::{load, save};

fn map(commit: &str) -> TestMap {
    let key = |number: u32| {
        let name = format!("{:x?}", Sha256::digest(number.to_le_bytes()).as_slice());
        ("a.rs".to_string(), name)
    };
    TestMap {
        commit: commit.to_string(),
        functions: (0..500).map(key).collect(),
        traces: Vec::new(),
    }
}

fn saved(maps: &[TestMap]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("xtask")).unwrap();
    maps.iter().for_each(|map| save(dir.path(), map).unwrap());
    let file = dir.path().join("xtask/test-map.zst");
    (dir, file)
}

#[test]
fn a_refresh_appends_a_small_piece_and_the_newest_map_is_loaded() {
    let (dir, file) = saved(&[map("0")]);
    let mut earlier = std::fs::read(&file).unwrap();
    let full = earlier.len();
    for commit in ["1", "2", "3"] {
        save(dir.path(), &map(commit)).unwrap();
        let packed = std::fs::read(&file).unwrap();
        assert!(packed.starts_with(&earlier));
        assert!((1..full / 20).contains(&(packed.len() - earlier.len())));
        assert_eq!(load(dir.path()), Ok(map(commit)));
        earlier = packed;
    }
}

#[test]
fn a_file_above_the_limit_starts_again_with_one_full_piece() {
    let (dir, file) = saved(&[map("0")]);
    let full = std::fs::read(&file).unwrap();
    let pieces = (1 << 16) / full.len();
    for (count, starts_again) in [(pieces, false), (pieces + 1, true)] {
        std::fs::write(&file, full.repeat(count)).unwrap();
        save(dir.path(), &map("0")).unwrap();
        assert_eq!(std::fs::read(&file).unwrap() == full, starts_again);
        assert_eq!(load(dir.path()), Ok(map("0")));
    }
}

#[test]
fn a_cut_or_changed_last_piece_is_refused_and_replaced_by_a_full_one() {
    let (dir, file) = saved(&[map("0")]);
    let full = std::fs::read(&file).unwrap();
    save(dir.path(), &map("1")).unwrap();
    let packed = std::fs::read(&file).unwrap();
    let mut changed = packed.clone();
    *changed.last_mut().unwrap() ^= 1;
    for damaged in [
        &packed[..packed.len() - 4],
        &packed[..full.len() + 2],
        &changed,
    ] {
        std::fs::write(&file, damaged).unwrap();
        let error = load(dir.path()).unwrap_err();
        assert!(
            error.starts_with("could not unpack xtask/test-map.zst"),
            "{error}"
        );
        save(dir.path(), &map("0")).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), full);
    }
}

#[test]
fn a_file_with_one_piece_and_no_checksum_is_loaded_and_extended() {
    let (dir, file) = saved(&[]);
    assert!(load(dir.path()).is_err());
    let packed = zstd::encode_all(map("0").encode().as_bytes(), 19).unwrap();
    std::fs::write(&file, &packed).unwrap();
    assert_eq!(load(dir.path()), Ok(map("0")));
    save(dir.path(), &map("1")).unwrap();
    assert!(std::fs::read(&file).unwrap().starts_with(&packed));
    assert_eq!(load(dir.path()), Ok(map("1")));
}
