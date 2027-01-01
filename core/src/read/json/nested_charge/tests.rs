use serde::de::DeserializeSeed;
use std::path::Path;

use super::super::tree::{Json, Literals};
use super::super::StrictValueSeed;
use super::*;
use crate::read::guard::Budget;

fn parse(text: &str, lits: &Literals) -> serde_json::Result<Json> {
    let mut de = serde_json::Deserializer::from_str(text);
    StrictValueSeed { path: "", lits }.deserialize(&mut de)
}

fn charged(text: &str) -> u64 {
    let lits = Literals::new(text.as_bytes());
    parse(text, &lits).expect("valid JSON");
    lits.charged()
}

fn chain(depth: usize) -> String {
    format!("{{\"a\":[{}{}]}}", "[".repeat(depth), "]".repeat(depth))
}

fn kinds() -> [Json; 6] {
    [
        Json::Null,
        Json::Int(1),
        Json::Str("x".into()),
        Json::Bool(true),
        Json::Array(vec![]),
        Json::Object(vec![]),
    ]
}

#[test]
fn an_element_is_charged_by_the_lists_around_it_and_its_kind() {
    for item in &kinds()[..4] {
        assert_eq!(element_bytes(1, item), 112, "{item}");
    }
    assert_eq!(element_bytes(1, &Json::Array(vec![])), 64);
    assert_eq!(element_bytes(1, &Json::Object(vec![])), 64);
    assert_eq!(
        element_bytes(1, &Json::Object(vec![("k".into(), Json::Null)])),
        224
    );
    for lists in [2, 3, 40] {
        for item in &kinds()[..4] {
            assert_eq!(element_bytes(lists, item), 152, "{lists} {item}");
        }
        assert_eq!(element_bytes(lists, &Json::Array(vec![])), 168);
        assert_eq!(element_bytes(lists, &Json::Object(vec![])), 168);
        assert_eq!(
            element_bytes(lists, &Json::Object(vec![("k".into(), Json::Null)])),
            296
        );
    }
}

#[test]
fn a_member_is_charged_only_inside_a_list() {
    for item in kinds() {
        assert_eq!(member_bytes(0, &item), 0, "{item}");
        for lists in [1, 2, 40] {
            assert_eq!(
                member_bytes(lists, &item),
                element_bytes(2, &item),
                "{item}"
            );
        }
    }
}

#[test]
fn flat_list_elements_are_charged_and_struct_columns_are_not() {
    assert_eq!(charged(r#"{"a":[1,2,3,"x",null,true]}"#), 6 * 112);
    assert_eq!(charged(r#"{"a":{"b":1,"c":"x"}}"#), 0);
    assert_eq!(charged(r#"{"a":{"b":[1],"c":{}}}"#), 112);
    assert_eq!(charged(r#"{"a":[]}"#), 0);
}

#[test]
fn lists_inside_a_list_are_charged_per_nesting_level() {
    assert_eq!(charged(r#"{"a":[[],[]]}"#), 2 * 64);
    assert_eq!(charged(r#"{"a":[[1,2]]}"#), 64 + 2 * 152);
    assert_eq!(charged(r#"{"a":[[[]]]}"#), 64 + 168);
    assert_eq!(charged(&chain(16)), 64 + 15 * 168);
}

#[test]
fn objects_inside_a_list_are_charged_with_their_members() {
    assert_eq!(charged(r#"{"a":[{}]}"#), 64);
    assert_eq!(charged(r#"{"a":[{},{}]}"#), 2 * 64);
    assert_eq!(charged(r#"{"a":[[{}]]}"#), 64 + 168);
    assert_eq!(charged(r#"{"a":[{"x":{}}]}"#), 224 + 168);
    assert_eq!(charged(r#"{"a":[{"x":1}]}"#), 224 + 152);
    assert_eq!(charged(r#"{"a":[{"x":{"y":1}}]}"#), 224 + 296 + 152);
    assert_eq!(charged(r#"{"a":{"b":{"c":[1]}}}"#), 112);
    assert_eq!(charged(r#"{"a":[{"t":[1,2]}]}"#), 224 + 168 + 2 * 152);
}

#[test]
fn a_record_over_the_allowance_stops_the_parse_with_the_budget_refusal() {
    let text = chain(8);
    let ledger_budget = Budget::new(Path::new("nested.json"), 64 + 3 * 168);
    let mut ledger = NestedLedger::new(ledger_budget.clone());
    let lits = ledger.literals(text.as_bytes());
    let parsed = parse(&text, &lits);
    assert!(parsed.is_err());
    assert!(lits.exhausted());
    let error = ledger.settle(&lits).unwrap_err();
    assert_eq!(error.kind(), "needs-memory");
    assert!(
        error
            .to_string()
            .contains("JSON nested-list state requires"),
        "{error}"
    );
    assert_eq!(ledger_budget.used(), 0);
}

#[test]
fn the_charge_is_accepted_at_the_limit_and_refused_one_byte_below_it() {
    let text = chain(8);
    let needed = 64 + 7 * 168;
    for (limit, accepted) in [(needed, true), (needed - 1, false)] {
        let budget = Budget::new(Path::new("nested.json"), limit);
        let mut ledger = NestedLedger::new(budget.clone());
        let lits = ledger.literals(text.as_bytes());
        let parsed = parse(&text, &lits);
        assert_eq!(parsed.is_ok(), accepted, "{limit}");
        assert_eq!(ledger.settle(&lits).is_ok(), accepted, "{limit}");
    }
}

#[test]
fn a_settled_charge_is_held_until_it_is_released() {
    let text = chain(4);
    let budget = Budget::new(Path::new("nested.json"), 1 << 20);
    let mut ledger = NestedLedger::new(budget.clone());
    for _ in 0..2 {
        let lits = ledger.literals(text.as_bytes());
        parse(&text, &lits).unwrap();
        ledger.settle(&lits).unwrap();
    }
    assert_eq!(budget.used(), 2 * (64 + 3 * 168));
    ledger.release();
    assert_eq!(budget.used(), 0);
}

#[test]
fn charges_settled_since_a_mark_can_be_given_back_without_the_earlier_ones() {
    let text = chain(4);
    let budget = Budget::new(Path::new("nested.json"), 1 << 20);
    let mut ledger = NestedLedger::new(budget.clone());
    let settle = |ledger: &mut NestedLedger| {
        let lits = ledger.literals(text.as_bytes());
        parse(&text, &lits).unwrap();
        ledger.settle(&lits).unwrap();
    };
    settle(&mut ledger);
    let mark = ledger.holding();
    settle(&mut ledger);
    settle(&mut ledger);
    assert_eq!(budget.used(), 3 * (64 + 3 * 168));
    ledger.release_since(mark);
    assert_eq!(budget.used(), 64 + 3 * 168);
    assert_eq!(ledger.holding(), mark);
}

#[test]
fn a_held_charge_shrinks_the_allowance_of_the_next_record() {
    let text = chain(4);
    let one = 64 + 3 * 168;
    let budget = Budget::new(Path::new("nested.json"), one + one / 2);
    let mut ledger = NestedLedger::new(budget);
    let first = ledger.literals(text.as_bytes());
    parse(&text, &first).unwrap();
    ledger.settle(&first).unwrap();
    let second = ledger.literals(text.as_bytes());
    let parsed = parse(&text, &second);
    assert!(parsed.is_err());
    assert!(second.exhausted());
}

fn parsed(text: &str, limit: u64) -> Result<super::super::tree::Record, crate::IqlebError> {
    let budget = Budget::new(Path::new("nested.json"), limit);
    let mut ledger = NestedLedger::new(budget);
    super::super::strict::parse_element(
        Path::new("nested.json"),
        1,
        text.as_bytes(),
        (1, 1),
        &mut ledger,
    )
}

#[test]
fn a_record_that_charges_nothing_holds_nothing() {
    let mut ledger = NestedLedger::new(Budget::new(Path::new("nested.json"), 1 << 20));
    let lits = ledger.literals(b"{\"a\":[1]}");
    ledger.settle(&lits).unwrap();
    assert_eq!(ledger.held.len(), 0);
}

#[test]
fn the_retry_after_an_out_of_range_number_counts_the_record_once() {
    let text = r#"{"a":[[1],[2]],"n":1e400}"#;
    let needed = 2 * (64 + 152);
    assert!(parsed(text, needed).is_ok());
    assert!(parsed(text, needed - 1).is_err());
}

#[test]
fn the_retry_starts_outside_every_list() {
    let text = r#"{"a":[[1],[1e400]]}"#;
    let needed = 2 * (64 + 152);
    assert!(parsed(text, needed).is_ok());
    assert!(parsed(text, needed - 1).is_err());
}

#[test]
fn the_retry_reads_the_literals_again_from_the_start() {
    let record = parsed(r#"{"a":18446744073709551615,"b":1e400}"#, u64::MAX).unwrap();
    assert_eq!(record[0].1, Json::Num("18446744073709551615".into()));
}
