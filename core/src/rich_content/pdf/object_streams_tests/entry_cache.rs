use super::*;
use crate::rich_content::pdf::objects::entry_cache::{range_probes, remembered_entries, PairState};
use std::hash::{BuildHasher, Hash};

fn separate_dictionary() -> Vec<u8> {
    format!("<< /K 1 /Pad ({}) >>", "x".repeat(20_000)).into_bytes()
}

fn entry(bytes: &[u8]) -> Option<Vec<u8>> {
    dictionary_entry(bytes, b"/K", &WorkControl::default())
        .expect("scans")
        .map(<[u8]>::to_vec)
}

fn found(bytes: &[u8], key: &str) -> bool {
    dictionary_entry(bytes, key.as_bytes(), &WorkControl::default())
        .expect("scans")
        .is_some()
}

fn looked_up_twice(bytes: &[u8]) {
    assert_eq!(entry(bytes), Some(b"1".to_vec()));
    assert_eq!(entry(bytes), Some(b"1".to_vec()));
}

#[test]
fn a_large_dictionary_outside_the_registered_buffers_is_never_remembered() {
    let registered = vec![0u8; 16];
    let _scope = EntryCacheScope::new([registered.as_slice()]);
    let mut outside = separate_dictionary();
    looked_up_twice(&outside);
    outside[4] = b'J';
    assert_eq!(entry(&outside), None);
}

#[test]
fn a_large_dictionary_just_after_a_registered_slice_of_the_same_allocation_is_never_remembered() {
    let dictionary = separate_dictionary();
    let mut allocation = vec![0u8; 16];
    allocation.extend_from_slice(&dictionary);
    let _scope = EntryCacheScope::new([&allocation[..16]]);
    looked_up_twice(&allocation[16..]);
    allocation[16 + 4] = b'J';
    assert_eq!(entry(&allocation[16..]), None);
}

#[test]
fn a_large_dictionary_inside_a_registered_buffer_is_remembered_until_the_scope_ends() {
    let mut buffer = separate_dictionary();
    {
        let _scope = EntryCacheScope::new([buffer.as_slice()]);
        looked_up_twice(&buffer);
        buffer[4] = b'J';
        assert_eq!(entry(&buffer), Some(b"1".to_vec()));
    }
    assert_eq!(entry(&buffer), None);
}

fn exact_dictionary(length: usize) -> Vec<u8> {
    let mut bytes = b"<< /K 1 /Pad (".to_vec();
    bytes.resize(length - 4, b'x');
    bytes.extend_from_slice(b") >>");
    assert_eq!(bytes.len(), length);
    bytes
}

fn remembered_after_rewrite(length: usize) -> bool {
    let mut buffer = exact_dictionary(length);
    let _scope = EntryCacheScope::new([buffer.as_slice()]);
    looked_up_twice(&buffer);
    buffer[4] = b'J';
    entry(&buffer).is_some()
}

#[test]
fn a_dictionary_filling_a_registered_buffer_is_remembered_from_exactly_the_minimum_size() {
    assert!(remembered_after_rewrite(256));
    assert!(remembered_after_rewrite(257));
    assert!(!remembered_after_rewrite(255));
}

#[test]
fn the_number_of_remembered_lookups_is_bounded() {
    let buffer = exact_dictionary(1024);
    let _scope = EntryCacheScope::new([buffer.as_slice()]);
    looked_up_twice(&buffer);
    let mut highest = 0;
    for length in 1..=10_000 {
        let key = format!("/K{length}").into_bytes();
        for _ in 0..2 {
            dictionary_entry(&buffer, &key, &WorkControl::default()).expect("scans");
            highest = highest.max(remembered_entries());
        }
    }
    assert!(highest <= 4096);
    assert!(highest >= 4096);
}

#[test]
fn a_long_key_is_never_remembered_and_a_short_one_is() {
    let long = "/L".to_string() + &"n".repeat(63);
    let short = "/L".to_string() + &"n".repeat(62);
    for (key, remembered) in [(long, false), (short, true)] {
        let mut buffer = format!("<< {key} 1 /Pad ({}) >>", "x".repeat(400)).into_bytes();
        let _scope = EntryCacheScope::new([buffer.as_slice()]);
        assert!(found(&buffer, &key));
        assert!(found(&buffer, &key));
        buffer[4] = b'J';
        assert_eq!(found(&buffer, &key), remembered, "{} bytes", key.len());
    }
}

#[test]
fn looking_up_the_registered_range_costs_a_logarithmic_number_of_probes() {
    let lookups = 200u64;
    let mut probes = Vec::new();
    for count in [64usize, 512] {
        let small: Vec<Vec<u8>> = (0..count - 1).map(|_| vec![0u8; 16]).collect();
        let dictionary = separate_dictionary();
        let mut buffers: Vec<&[u8]> = small.iter().map(Vec::as_slice).collect();
        buffers.push(dictionary.as_slice());
        let _scope = EntryCacheScope::new(buffers);
        for _ in 0..lookups {
            assert_eq!(entry(&dictionary), Some(b"1".to_vec()));
        }
        probes.push(range_probes());
    }
    assert!(probes[1] <= probes[0] * 2, "{probes:?}");
    assert!(probes[1] < lookups * 25, "{probes:?}");
}

#[test]
fn registered_buffers_are_found_whatever_order_they_were_registered_in() {
    let mut allocation = Vec::new();
    for _ in 0..3 {
        allocation.extend_from_slice(&separate_dictionary());
    }
    let length = allocation.len() / 3;
    let _scope = EntryCacheScope::new([
        &allocation[2 * length..],
        &allocation[length..2 * length],
        &allocation[..length],
    ]);
    looked_up_twice(&allocation[..length]);
    allocation[4] = b'J';
    assert_eq!(entry(&allocation[..length]), Some(b"1".to_vec()));
}

#[test]
fn nothing_is_remembered_from_one_scope_to_the_next() {
    let mut buffer = exact_dictionary(1024);
    {
        let _first = EntryCacheScope::new([buffer.as_slice()]);
        assert_eq!(entry(&buffer), Some(b"1".to_vec()));
    }
    buffer[4] = b'J';
    let _second = EntryCacheScope::new([buffer.as_slice()]);
    assert_eq!(entry(&buffer), None);
}

fn hashed(value: impl Hash) -> u64 {
    PairState::default().hash_one(value)
}

#[test]
fn the_dictionary_and_key_hash_tells_positions_and_bytes_apart() {
    assert_ne!(hashed((1usize, 2usize)), hashed((2usize, 1usize)));
    assert_ne!(hashed((1usize, 2usize)), hashed((1usize, 3usize)));
    assert_ne!(hashed(b"ab".to_vec()), hashed(b"ba".to_vec()));
    assert_ne!(hashed(b"ab".to_vec()), hashed(b"ac".to_vec()));
}
