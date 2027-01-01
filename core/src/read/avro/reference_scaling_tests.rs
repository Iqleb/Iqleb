use super::oversized::oversized_value;
use super::plan::plan_value;
use super::reuse::ensure_reuse_within_limit;
use super::schema::{validate_schema_resources, STEPS};
use super::width::reference_bytes;
use crate::test_support::Xorshift;
use apache_avro::schema::ResolvedSchema;
use apache_avro::types::Value;
use apache_avro::{Schema, Writer};
use std::path::Path;

const REFERENCES: usize = 64;
const SLACK: u64 = 256;
const SEEDS: [u64; 3] = [3, 11, 29];

fn family(count: usize, seed: u64) -> String {
    let mut seed = Xorshift(seed);
    let space = (0..count)
        .map(|_| char::from(b'a' + (seed.next() % 26) as u8))
        .collect::<String>();
    let members = (0..count)
        .map(|index| format!(r#"{{"name":"f{index}","type":"Leaf"}}"#))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        r#"{{"type":"record","name":"Row","namespace":"{space}","fields":[{{"name":"first","type":{{"type":"record","name":"Leaf","fields":[{{"name":"x","type":"long"}}]}}}},{members}]}}"#
    )
}

fn measure(run: impl FnOnce()) -> u64 {
    STEPS.with(|total| total.set(0));
    run();
    STEPS.with(|total| total.get())
}

fn assert_bounded(run: impl Fn(usize, u64)) {
    for seed in SEEDS {
        for count in [REFERENCES, 8 * REFERENCES] {
            let steps = measure(|| run(count, seed));
            let bound = reference_bytes(family(count, seed).as_bytes());
            assert!(steps > 0);
            assert!(
                steps <= 2 * bound + SLACK,
                "seed {seed}: {steps} steps for {count} references, bound {bound}"
            );
        }
    }
}

fn parsed(count: usize, seed: u64) -> Schema {
    Schema::parse_str(&family(count, seed)).unwrap()
}

#[test]
fn avro_reference_validation_steps_stay_within_the_header_budget() {
    assert_bounded(|count, seed| {
        let schema = parsed(count, seed);
        let resolved = ResolvedSchema::try_from(&schema).unwrap();
        validate_schema_resources(
            &schema,
            resolved.get_names(),
            "row",
            0,
            &mut Vec::new(),
            Path::new("family.avro"),
        )
        .unwrap();
    });
}

#[test]
fn avro_reference_planning_steps_stay_within_the_header_budget() {
    assert_bounded(|count, seed| {
        let schema = parsed(count, seed);
        let resolved = ResolvedSchema::try_from(&schema).unwrap();
        plan_value(
            &schema,
            resolved.get_names(),
            "row",
            0,
            &mut Vec::new(),
            Path::new("family.avro"),
        )
        .unwrap();
    });
}

#[test]
fn avro_reference_reuse_count_steps_stay_within_the_header_budget() {
    assert_bounded(|count, seed| {
        let schema = parsed(count, seed);
        let resolved = ResolvedSchema::try_from(&schema).unwrap();
        ensure_reuse_within_limit(&schema, resolved.get_names(), Path::new("family.avro")).unwrap();
    });
}

#[test]
fn avro_reference_row_scan_steps_stay_within_the_header_budget() {
    let dir = tempfile::tempdir().unwrap();
    assert_bounded(|count, seed| {
        let schema = parsed(count, seed);
        let leaf = || Value::Record(vec![("x".to_string(), Value::Long(1))]);
        let mut fields = vec![("first".to_string(), leaf())];
        fields.extend((0..count).map(|index| (format!("f{index}"), leaf())));
        let mut writer = Writer::new(&schema, Vec::new()).unwrap();
        writer.append_value_ref(&Value::Record(fields)).unwrap();
        let path = dir.path().join(format!("family-{count}-{seed}.avro"));
        std::fs::write(&path, writer.into_inner().unwrap()).unwrap();
        STEPS.with(|total| total.set(0));
        oversized_value(&path);
    });
}

#[test]
fn avro_reference_header_budget_tracks_the_work_it_bounds() {
    for seed in SEEDS {
        let small = reference_bytes(family(REFERENCES, seed).as_bytes());
        let large = reference_bytes(family(8 * REFERENCES, seed).as_bytes());
        assert!(small > 0);
        assert!(large >= 8 * small);
    }
}
