use super::*;
use crate::read::json::parse_json;
use crate::read::json::tree::Json;
use crate::test_support::Lcg;
use crate::Position;
use std::path::PathBuf;

fn json_reader_family(seed: u64, n: usize) -> Vec<String> {
    let mut rng = Lcg(seed);
    let mut wide = String::from("{\"c\":{");
    for i in 0..n {
        if i > 0 {
            wide.push(',');
        }
        wide.push_str(&format!("\"m{i}\":{}", rng.next() % 1000));
    }
    wide.push_str("}}");
    let mut records = vec![wide];
    for _ in 0..n {
        records.push(format!("{{\"c\":{{\"m{}\":1}}}}", rng.next() as usize % n));
    }
    records
}

fn fold_steps(records: &[String]) -> u64 {
    let path = PathBuf::from("family.jsonl");
    let mut cols = JsonColumns::default();
    STEPS.with(|steps| steps.set(0));
    for record in records {
        let Json::Object(map) = parse_json(record) else {
            panic!("object");
        };
        for (key, value) in &map {
            let idx = cols.intern(&path, key, Position::Line(1)).expect("intern");
            cols.fold(&path, idx, FieldFacts::of(value), Position::Line(1))
                .expect("fold");
        }
    }
    STEPS.with(|steps| steps.get())
}

#[test]
fn fold_work_is_linear_in_the_count() {
    let n = 400;
    let small = fold_steps(&json_reader_family(7, n));
    let large = fold_steps(&json_reader_family(7, 8 * n));
    assert!(large <= 8 * small + 1000, "{small} {large}");
}
