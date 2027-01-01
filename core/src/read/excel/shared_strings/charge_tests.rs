use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering};

use super::{from_temp_file, SharedStrings};

fn table(xml: &str) -> SharedStrings {
    let mut temp = tempfile::tempfile().unwrap();
    temp.write_all(xml.as_bytes()).unwrap();
    from_temp_file(temp).unwrap()
}

fn two_strings() -> SharedStrings {
    table(r#"<sst><si><t>abcde</t></si><si><t>fg</t></si></sst>"#)
}

#[test]
fn references_totalling_the_ceiling_resolve() {
    let strings = two_strings();
    let charged = AtomicU64::new(0);
    let mut reader = strings.reader(&charged, 15, 1);
    for _ in 0..3 {
        assert_eq!(reader.resolve(0).unwrap(), "abcde");
    }
    assert_eq!(charged.load(Ordering::Relaxed), 15);
}

#[test]
fn one_byte_past_the_ceiling_is_refused_as_a_bomb() {
    let strings = two_strings();
    let charged = AtomicU64::new(0);
    let mut reader = strings.reader(&charged, 15, 1);
    for _ in 0..3 {
        reader.resolve(0).unwrap();
    }
    let err = reader.resolve(1).unwrap_err();
    assert_eq!(err.kind(), "decompression-bomb");
}

#[test]
fn a_cached_string_is_charged_on_every_reference() {
    let strings = two_strings();
    let charged = AtomicU64::new(0);
    let mut reader = strings.reader(&charged, 9, 1);
    reader.resolve(0).unwrap();
    assert!(reader.resolve(0).is_err());
}

#[test]
fn readers_sharing_a_counter_share_the_ceiling() {
    let strings = two_strings();
    let charged = AtomicU64::new(0);
    strings.reader(&charged, 10, 1).resolve(0).unwrap();
    assert!(strings.reader(&charged, 10, 1).resolve(0).is_ok());
    assert!(strings.reader(&charged, 10, 1).resolve(1).is_err());
}

#[test]
fn readers_with_their_own_counters_do_not_share_it() {
    let strings = two_strings();
    for _ in 0..3 {
        strings.reader(&AtomicU64::new(0), 5, 1).resolve(0).unwrap();
    }
}

#[test]
fn a_counter_that_cannot_grow_further_still_refuses() {
    let strings = two_strings();
    let charged = AtomicU64::new(u64::MAX - 1);
    assert!(strings
        .reader(&charged, u64::MAX - 1, 1)
        .resolve(0)
        .is_err());
    assert_eq!(charged.load(Ordering::Relaxed), u64::MAX);
}

#[test]
fn an_unlimited_reader_never_refuses() {
    let strings = two_strings();
    let charged = AtomicU64::new(0);
    let mut reader = strings.reader(&charged, u64::MAX, 1);
    for _ in 0..1000 {
        reader.resolve(0).unwrap();
    }
}

#[test]
fn entity_references_and_cdata_are_charged_as_decoded_text() {
    let strings = table(
        r#"<sst><si><t>a&amp;b&#x78;</t></si><si><t><![CDATA[<<>>]]></t></si><si><r><t>é</t></r><r><t>日</t></r></si></sst>"#,
    );
    for (index, bytes) in [(0, 4), (1, 4), (2, 5)] {
        strings
            .reader(&AtomicU64::new(0), bytes, 1)
            .resolve(index)
            .unwrap();
        assert!(strings
            .reader(&AtomicU64::new(0), bytes - 1, 1)
            .resolve(index)
            .is_err());
    }
}
