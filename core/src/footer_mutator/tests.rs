use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use crate::read::parquet_guard::check_footer_metadata;

use super::{is_footer_shaped, mutate_metadata_region, SplitMix64, MAGIC, TRAILER_SIZE};

fn people_footer_region() -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/people.parquet");
    let mut file = File::open(&path).unwrap();
    let len = file.metadata().unwrap().len();
    let mut trailer = [0u8; 8];
    file.seek(SeekFrom::Start(len - 8)).unwrap();
    file.read_exact(&mut trailer).unwrap();
    let metadata_len = u32::from_le_bytes(trailer[..4].try_into().unwrap()) as u64;
    let mut region = Vec::new();
    region.extend_from_slice(&MAGIC);
    file.seek(SeekFrom::Start(len - 8 - metadata_len)).unwrap();
    file.take(metadata_len).read_to_end(&mut region).unwrap();
    region.extend_from_slice(&trailer);
    region
}

#[test]
fn mutation_is_deterministic_in_the_seed() {
    let region = people_footer_region();
    for seed in [0u32, 1, 7, 12345, u32::MAX] {
        let mut a = region.clone();
        let mut b = region.clone();
        mutate_metadata_region(seed, &mut a, region.len());
        mutate_metadata_region(seed, &mut b, region.len());
        assert_eq!(a, b, "seed {seed} produced different mutations");
    }
}

#[test]
fn different_seeds_produce_different_mutations() {
    let region = people_footer_region();
    let mut distinct = std::collections::HashSet::new();
    for seed in 0..256u32 {
        let mut buf = region.clone();
        mutate_metadata_region(seed, &mut buf, region.len());
        assert_ne!(buf, region, "seed {seed} produced a no-op mutation");
        distinct.insert(buf);
    }
    assert!(
        distinct.len() > 100,
        "expected many distinct mutations across 256 seeds, got {}",
        distinct.len()
    );
}

#[test]
fn only_the_metadata_region_is_mutated() {
    let region = people_footer_region();
    let metadata_end = region.len() - TRAILER_SIZE;
    for seed in 0..512u32 {
        let mut buf = region.clone();
        let size = mutate_metadata_region(seed, &mut buf, region.len());
        assert_eq!(size, region.len());
        assert_eq!(&buf[..4], &region[..4]);
        assert_eq!(&buf[metadata_end..], &region[metadata_end..]);
    }
}

#[test]
fn never_panics_and_stays_in_bounds_on_arbitrary_input() {
    let mut rng = SplitMix64::new(0xDEAD_BEEF);
    for _ in 0..2000 {
        let len = (rng.next() % 128) as usize;
        let mut buf: Vec<u8> = (0..len).map(|_| (rng.next() & 0xFF) as u8).collect();
        let seed = (rng.next() & 0xFFFF_FFFF) as u32;
        let len = buf.len();
        let size = mutate_metadata_region(seed, &mut buf, len);
        assert!(size <= len);
    }
    let mut empty: Vec<u8> = Vec::new();
    assert_eq!(mutate_metadata_region(42, &mut empty, 0), 0);
    let mut tiny = vec![0x50u8];
    assert_eq!(mutate_metadata_region(42, &mut tiny, 1), 1);
    let region = people_footer_region();
    let mut buf = region.clone();
    let size = mutate_metadata_region(7, &mut buf, region.len() - 10);
    assert_eq!(size, region.len() - 10);
    assert_eq!(
        buf, region,
        "a non-footer-shaped truncated buffer must be untouched"
    );
}

#[test]
fn minimal_footer_shaped_buffer_has_no_metadata_region_to_mutate() {
    let mut buf = Vec::new();
    buf.extend_from_slice(&MAGIC);
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&MAGIC);
    assert!(is_footer_shaped(&buf, buf.len()));
    let len = buf.len();
    assert_eq!(mutate_metadata_region(1, &mut buf, len), len);
}

#[test]
fn footer_shape_detection() {
    let region = people_footer_region();
    assert!(is_footer_shaped(&region, region.len()));
    assert!(!is_footer_shaped(&[], 0));
    assert!(!is_footer_shaped(&region, 4));
    let mut no_magic = region.clone();
    no_magic[0] = 0;
    assert!(!is_footer_shaped(&no_magic, no_magic.len()));
    let mut no_trailer = region.clone();
    let last = no_trailer.len() - 1;
    no_trailer[last] = 0;
    assert!(!is_footer_shaped(&no_trailer, no_trailer.len()));
    let mut overrun = region.clone();
    let meta_len = overrun.len() - TRAILER_SIZE;
    let len_field = overrun.len() - 8..overrun.len() - 4;
    overrun[len_field].copy_from_slice(&((meta_len + 100) as u32).to_le_bytes());
    assert!(!is_footer_shaped(&overrun, overrun.len()));
}

#[test]
fn mutated_footers_walk_or_reject_cleanly() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let region = people_footer_region();
    for seed in 0..128u32 {
        let mut buf = region.clone();
        let size = mutate_metadata_region(seed, &mut buf, region.len());
        buf.truncate(size);
        let path = dir.join(format!("m_{seed}.parquet"));
        std::fs::write(&path, &buf).unwrap();
        let mut file = File::open(&path).unwrap();
        match check_footer_metadata(&path, &mut file) {
            Ok(()) => {}
            Err(e) => assert!(
                matches!(e.kind(), "invalid-data" | "document-refused"),
                "seed {seed}: mutated footer failed with {}, not invalid-data or document-refused",
                e.kind()
            ),
        }
    }
}
