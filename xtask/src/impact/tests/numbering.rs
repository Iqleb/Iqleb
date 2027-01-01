use super::super::record::numbered;

#[test]
fn functions_are_numbered_in_sorted_order_without_repeats() {
    let key = |path: &str, name: &str| (path.to_string(), name.to_string());
    let located = [
        ("s1", Some(key("b.rs", "|fn a"))),
        ("s2", None),
        ("s3", Some(key("a.rs", "|fn z"))),
        ("s4", Some(key("a.rs", "|fn b"))),
        ("s5", Some(key("a.rs", "|fn z"))),
    ];
    let located = located
        .map(|(symbol, key)| (symbol.to_string(), key))
        .into();
    let sorted = [
        (key("a.rs", "|fn b"), 0),
        (key("a.rs", "|fn z"), 1),
        (key("b.rs", "|fn a"), 2),
    ];
    assert_eq!(numbered(&located), sorted.into());
}
