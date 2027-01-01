use std::path::Path;

use super::Budget;

#[test]
fn an_extended_charge_is_limited_and_released_whole() {
    let budget = Budget::new(Path::new("t.dbf"), 10);
    let mut charge = budget.reserve("a test", 4).unwrap();
    charge.extend("a test", 6).unwrap();
    assert_eq!(budget.used(), 10);
    assert!(charge.extend("a test", 1).is_err());
    assert_eq!(budget.used(), 10);
    drop(charge);
    assert_eq!(budget.used(), 0);
}
