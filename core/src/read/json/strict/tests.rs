use crate::test_support::Lcg;
use serde::de::DeserializeSeed;

use super::super::tree::Literals;
use super::record::{StrictValueSeed, STRICT_MAP_STEPS};

fn json_reader_family(seed: u64, n: usize) -> String {
    let mut rng = Lcg(seed);
    let levels = 100;
    let width = n / levels + 1;
    let mut text = String::new();
    for level in 0..levels {
        let letter = (b'a' + (rng.next() % 26) as u8) as char;
        text.push_str(&format!(
            "{{\"{}{level}\":",
            letter.to_string().repeat(width)
        ));
    }
    text.push('{');
    for i in 0..n {
        if i > 0 {
            text.push(',');
        }
        text.push_str(&format!("\"{i:08}\":{}", rng.next() % 10));
    }
    text.push('}');
    text.push_str(&"}".repeat(levels));
    text
}

fn steps(text: &str) -> u64 {
    STRICT_MAP_STEPS.with(|steps| steps.set(0));
    let lits = Literals::new(text.as_bytes());
    let mut de = serde_json::Deserializer::from_str(text);
    StrictValueSeed {
        path: "",
        lits: &lits,
    }
    .deserialize(&mut de)
    .expect("valid JSON");
    STRICT_MAP_STEPS.with(|steps| steps.get())
}

#[test]
fn strict_map_steps_are_linear_in_the_count() {
    for seed in 1..=3 {
        let n = 2000;
        let small = steps(&json_reader_family(seed, n));
        let large = steps(&json_reader_family(seed, 8 * n));
        assert!(large <= 8 * small + 4096, "seed {seed}: {small} -> {large}");
    }
}

#[test]
fn nested_duplicate_keys_keep_their_dotted_path() {
    let text = r#"{"a":{"b":{"c":1,"c":2}}}"#;
    let lits = Literals::new(text.as_bytes());
    let mut de = serde_json::Deserializer::from_str(text);
    let err = StrictValueSeed {
        path: "",
        lits: &lits,
    }
    .deserialize(&mut de)
    .unwrap_err();
    assert!(err.to_string().contains("duplicate key 'a.b.c' in record"));
}
