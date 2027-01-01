use arrow::datatypes::{DataType, Field, Schema};
use std::path::Path;
use std::sync::Arc;

use super::super::element_charge::ElementCharge;
use crate::read::guard::Budget;
use crate::read::json::NestedLedger;

fn charge(limit: u64) -> (ElementCharge, Budget) {
    let budget = Budget::new(Path::new("stream.jsonl"), limit);
    (
        ElementCharge::new(NestedLedger::new(budget.clone()), &Schema::empty()),
        budget,
    )
}

fn held_after(text: &[u8], pieces: usize) -> u64 {
    let (mut counter, budget) = charge(u64::MAX);
    for piece in text.chunks(pieces) {
        counter.feed(piece).unwrap();
    }
    counter.settle().unwrap();
    budget.used()
}

#[test]
fn list_elements_are_counted_by_their_separators_whatever_the_chunking() {
    let text = br#"{"a":[1,2,3,4],"b":"x,y","c":[[5,6],"p\",q\\",7]}"#;
    for pieces in [1, 2, 3, 7, text.len()] {
        assert_eq!(held_after(text, pieces), 6 * 40, "pieces of {pieces}");
    }
}

#[test]
fn members_outside_a_list_are_not_charged() {
    assert_eq!(held_after(br#"{"a":1,"b":2,"c":{"d":3,"e":4}}"#, 5), 0);
}

#[test]
fn a_newline_ends_the_record_and_its_count() {
    let (mut counter, budget) = charge(u64::MAX);
    counter.feed(b"{\"a\":[1,2,3]}\n{\"a\":[1,2]}\n").unwrap();
    assert_eq!(budget.used(), 3 * 40);
    counter.release();
    assert_eq!(budget.used(), 0);
}

#[test]
fn a_record_over_the_budget_is_refused_before_it_ends() {
    let (mut counter, budget) = charge(10 * 40);
    let mut text = b"{\"a\":[0".to_vec();
    text.extend(std::iter::repeat_n(&b",0"[..], 20).flatten());
    let error = counter.feed(&text).unwrap_err();
    assert_eq!(error.kind(), "needs-memory", "{error}");
    assert_eq!(budget.used(), 0);
}

#[test]
fn a_record_at_the_budget_is_accepted() {
    let (mut counter, budget) = charge(3 * 40);
    counter.feed(b"{\"a\":[0,0,0,0]}\n").unwrap();
    assert_eq!(budget.used(), 3 * 40);
}

#[test]
fn an_empty_list_of_objects_is_not_charged_a_cell() {
    let fields = vec![Field::new("k", DataType::Int64, true)];
    let item = Field::new("item", DataType::Struct(fields.into()), true);
    let schema = Schema::new(vec![Field::new("e", DataType::List(Arc::new(item)), true)]);
    for (line, bytes) in [("{\"e\":[ ]}\n", 0), ("{\"e\":[ {\"k\":1}]}\n", 16)] {
        let budget = Budget::new(Path::new("family.jsonl"), u64::MAX);
        let mut charge = ElementCharge::new(NestedLedger::new(budget.clone()), &schema);
        charge.feed(line.as_bytes()).expect("the line is charged");
        let grid = charge.grid(1).expect("the grid fits");
        assert_eq!(budget.used(), bytes, "{line}");
        drop(grid);
    }
}
