use iqleb_core::{FixedWidths, MAX_FIXED_COLUMNS, MAX_FIXED_LINE_CHARS};

#[test]
fn widths_and_pairs_describe_the_same_columns() {
    assert_eq!(
        FixedWidths::parse("10,5,8").unwrap(),
        FixedWidths::parse("1-10,11-15,16-23").unwrap()
    );
    assert_eq!(
        FixedWidths::parse(" 2 , 3 ").unwrap().columns(),
        [(0, 2), (2, 3)]
    );
}

#[test]
fn bad_layouts_refuse_with_a_reason() {
    let too_wide = format!("{}", MAX_FIXED_LINE_CHARS + 1);
    let too_many = vec!["1"; MAX_FIXED_COLUMNS + 1].join(",");
    for (raw, why) in [
        ("", "empty"),
        ("10,,5", "empty"),
        ("10,0", "0"),
        ("10,-5", "mixes"),
        ("10,x", "not a whole number"),
        ("1-5,3-8", "overlaps"),
        ("5-1", "ends before"),
        ("1-5,6", "mixes"),
        ("1.5", "not a whole number"),
        (too_wide.as_str(), "above"),
        (too_many.as_str(), "more than"),
    ] {
        let error = FixedWidths::parse(raw).expect_err(raw).to_string();
        assert!(error.contains(why), "{raw}: {error}");
    }
}
