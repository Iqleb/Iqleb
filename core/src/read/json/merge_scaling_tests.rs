use super::discovery::Discovery;
use super::infer::STEPS;
use crate::test_support::Lcg;
use crate::Position;
use std::path::Path;

const SEED: u64 = 0x9E37_79B9_7F4A_7C15;
const COUNT: usize = 256;
const SLACK: usize = 64;

fn family_record(count: usize, seed: u64) -> Vec<u8> {
    let mut state = Lcg(seed);
    let items: Vec<String> = (0..count)
        .map(|index| format!("{{\"k{index}x{}\":1}}", state.next() % 1000))
        .collect();
    format!("{{\"v\":[{}]}}", items.join(",")).into_bytes()
}

fn steps_for(count: usize) -> usize {
    let bytes = family_record(count, SEED);
    STEPS.with(|steps| steps.set(0));
    let mut discovery = Discovery::new();
    discovery
        .observe(Path::new("family.jsonl"), &bytes, Position::Line(1), || {
            unreachable!("the family is valid JSON")
        })
        .expect("discovery accepts the family");
    STEPS.with(|steps| steps.get() as usize)
}

#[test]
fn merge_steps_grow_linearly_from_n_to_8n() {
    let small = steps_for(COUNT);
    let large = steps_for(COUNT * 8);
    assert!(small > 0);
    assert!(
        large <= 8 * small + SLACK,
        "{} items took {large} steps, {COUNT} items took {small}",
        COUNT * 8
    );
}

fn records_steps_for(count: usize) -> usize {
    let mut state = Lcg(SEED);
    STEPS.with(|steps| steps.set(0));
    let mut discovery = Discovery::new();
    for index in 0..count {
        let record = format!("{{\"v\":{{\"k{index}x{}\":1}}}}", state.next() % 1000);
        discovery
            .observe(
                Path::new("family.jsonl"),
                record.as_bytes(),
                Position::Line(index + 1),
                || unreachable!("the family is valid JSON"),
            )
            .expect("discovery accepts the family");
    }
    STEPS.with(|steps| steps.get() as usize)
}

#[test]
fn merge_steps_across_records_grow_linearly_from_n_to_8n() {
    let small = records_steps_for(COUNT);
    let large = records_steps_for(COUNT * 8);
    assert!(small > 0);
    assert!(
        large <= 8 * small + SLACK,
        "{} records took {large} steps, {COUNT} records took {small}",
        COUNT * 8
    );
}
