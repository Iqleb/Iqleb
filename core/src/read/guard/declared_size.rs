use super::*;
use ::zip::CompressionMethod::{Deflated, Stored};

const LIMIT: u64 = 64 * 1024 * 1024;

#[test]
fn deflate_cannot_expand_past_1032_to_1() {
    assert!(!declared_size_impossible(Deflated, 1000, 1000 * 1032));
    assert!(declared_size_impossible(Deflated, 1000, 1000 * 1032 + 1));
    assert!(declared_size_impossible(Deflated, 1000, 1000 * 1033));
    assert!(declared_size_impossible(Deflated, 0, 1));
    assert!(!declared_size_impossible(Deflated, 0, 0));
    assert!(!declared_size_impossible(Deflated, u64::MAX, u64::MAX));
}

#[test]
fn stored_declares_exactly_its_compressed_size() {
    assert!(!declared_size_impossible(Stored, 500, 500));
    assert!(declared_size_impossible(Stored, 500, 501));
    assert!(declared_size_impossible(Stored, 500, 499));
}

#[test]
fn methods_with_no_known_ceiling_are_never_impossible() {
    assert!(!declared_size_impossible(
        ::zip::CompressionMethod::SHRINK,
        1,
        u64::MAX
    ));
}

#[test]
fn damage_needs_the_declared_size_past_the_limit() {
    assert!(!declared_size_damaged(Deflated, 1, LIMIT, LIMIT));
    assert!(declared_size_damaged(Deflated, 1, LIMIT + 1, LIMIT));
    assert!(!declared_size_damaged(
        Deflated,
        LIMIT / 1032 + 1,
        LIMIT + 1,
        LIMIT
    ));
    let compressed = (LIMIT + 1).div_ceil(1032);
    assert!(!declared_size_damaged(
        Deflated,
        compressed,
        LIMIT + 1,
        LIMIT
    ));
    assert!(declared_size_damaged(
        Deflated,
        compressed - 1,
        LIMIT + 1,
        LIMIT
    ));
}
