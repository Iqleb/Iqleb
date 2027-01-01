use super::*;

#[test]
fn pages_reserve_before_retention_and_hold_credit_through_take() {
    let budget = PageBudget::new(1024);
    let mut pages = Pages {
        charge: PageCharge(budget.clone(), 0),
        page_metadata_bytes: 256,
        blobs: Vec::new(),
    };
    let first = pages.put(Bytes::from(vec![0; 768])).unwrap();
    assert!(pages.put(Bytes::from_static(b"x")).is_err());
    let value = pages.take(first).unwrap();
    assert_eq!(value.len(), 768);
    assert_eq!(budget.used.load(Ordering::Relaxed), 1024);
    drop(value);
    drop(pages);
    assert_eq!(budget.used.load(Ordering::Relaxed), 0);
}

#[test]
fn metadata_credit_is_not_recycled_after_row_group_retirement() {
    let budget = MetadataBudget::new(1024);
    budget.reserve(1024).unwrap();
    assert!(budget.reserve(1).is_err());
    assert!(budget.reserve(usize::MAX).is_err());
    assert_eq!(budget.used.load(Ordering::Relaxed), 1024);
}
