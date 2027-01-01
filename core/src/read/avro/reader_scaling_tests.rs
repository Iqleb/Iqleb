use super::oversized::{invalid_text, oversized_value, BASE_UNCHARGED_WORK, WALK_STEPS};
use super::pairing::{push_bytes, push_long};
use crate::test_support::Xorshift;
use std::path::Path;

const SLACK: u64 = 4 * BASE_UNCHARGED_WORK;
const BASE: u64 = 256;
const FAMILIES: u64 = 12;

pub(super) fn long(out: &mut Vec<u8>, value: u64) {
    push_long(out, value as i64);
}

pub(super) fn write_file(path: &Path, schema: &str, blocks: &[(u64, impl AsRef<[u8]>)]) {
    let sync = [0xa5; 16];
    let mut out = b"Obj\x01".to_vec();
    long(&mut out, 2);
    push_bytes(&mut out, b"avro.schema");
    push_bytes(&mut out, schema.as_bytes());
    push_bytes(&mut out, b"avro.codec");
    push_bytes(&mut out, b"null");
    long(&mut out, 0);
    out.extend(sync);
    for (count, payload) in blocks {
        let payload = payload.as_ref();
        long(&mut out, *count);
        long(&mut out, payload.len() as u64);
        out.extend(payload);
        out.extend(sync);
    }
    std::fs::write(path, out).unwrap();
}

fn nested_schema(depth: u64, map: bool, leaf: &str) -> String {
    let mut schema = leaf.to_string();
    for level in 0..depth {
        schema = if map && level.is_multiple_of(2) {
            format!(r#"{{"type":"map","values":{schema}}}"#)
        } else {
            format!(r#"{{"type":"array","items":{schema}}}"#)
        };
    }
    schema
}

fn nested_payload(out: &mut Vec<u8>, depth: u64, map: bool, counts: &[u64], text: bool) {
    let count = counts[(depth - 1) as usize];
    long(out, count);
    for _ in 0..count {
        if map && (depth - 1).is_multiple_of(2) {
            push_bytes(out, b"k");
        }
        if depth > 1 {
            nested_payload(out, depth - 1, map, counts, text);
        } else if text {
            push_bytes(out, b"v");
        }
    }
    long(out, 0);
}

fn family_file(path: &Path, family: u64, scale: u64) -> bool {
    let mut seed = Xorshift(family * 0x9e37_79b9 + 1);
    let kind = seed.next() % 3;
    let text = seed.next().is_multiple_of(2);
    let depth = if text { 1 } else { 1 + seed.next() % 3 };
    let map = seed.next().is_multiple_of(2) && depth == 1;
    let counts: Vec<u64> = (0..depth)
        .map(|level| {
            let grows = level == 0 || level == depth - 1;
            (BASE + seed.next() % BASE) * if grows { scale } else { 1 }
        })
        .collect();
    let blocks = (BASE + seed.next() % BASE) * scale;
    let leaf = if text { r#""string""# } else { r#""null""# };
    match kind {
        0 | 1 => {
            let mut schema = nested_schema(depth, map, leaf);
            if kind == 1 {
                schema = format!(
                    r#"{{"type":"record","name":"R","fields":[{{"name":"a","type":{schema}}}]}}"#
                );
            }
            let mut payload = Vec::new();
            nested_payload(&mut payload, depth, map, &counts, text);
            write_file(path, &schema, &[(1, payload)]);
        }
        _ => {
            let schema = r#"{"type":"record","name":"R","fields":[{"name":"a","type":"null"}]}"#;
            let blocks: Vec<(u64, Vec<u8>)> =
                (0..blocks).map(|_| (counts[0], Vec::new())).collect();
            write_file(path, schema, &blocks);
        }
    }
    text
}

fn steps_for(dir: &Path, family: u64, scale: u64) -> u64 {
    let path = dir.join(format!("family-{family}-{scale}.avro"));
    let text = family_file(&path, family, scale);
    WALK_STEPS.with(|steps| steps.set(0));
    if text {
        invalid_text(&path);
    } else {
        oversized_value(&path);
    }
    WALK_STEPS.with(|steps| steps.get())
}

#[test]
fn scan_steps_grow_linearly_from_n_to_8n_across_seeded_families() {
    let dir = tempfile::tempdir().unwrap();
    for family in 0..FAMILIES {
        let small = steps_for(dir.path(), family, 1);
        let large = steps_for(dir.path(), family, 8);
        assert!(small > 0, "family {family} did no work");
        assert!(
            large <= 8 * small + SLACK,
            "family {family}: {large} steps at 8N, {small} at N"
        );
    }
}
