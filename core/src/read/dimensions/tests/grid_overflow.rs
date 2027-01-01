use super::*;

#[test]
fn a_ref_calamine_would_overflow_on_is_unaddressable() {
    for dim in [
        "A1:ZZZZZZZZZZZZZZ1",
        "A1:B99999999999999999999",
        "AAAAAAA1:AAAAAAA5",
        "A1:B9999999999",
    ] {
        assert!(
            unaddressable_reason(dim).is_some(),
            "{dim} must be refused before calamine parses it"
        );
    }
    assert_eq!(
        unaddressable_reason("C5:A1").as_deref(),
        Some("whose last cell precedes its first")
    );
}

#[test]
fn an_ordinary_or_unparseable_ref_is_not_refused() {
    for dim in [
        "A1:C4",
        "A1",
        "A1:XFD1048576",
        "",
        "nonsense",
        "!!!",
        "A0:B0",
        "1:2",
        "أقلب1:C4",
        "A1B:C4",
    ] {
        assert_eq!(unaddressable_reason(dim), None, "{dim} must pass through");
    }
}

#[test]
fn one_column_past_the_grid_is_refused_although_calamine_survives_it() {
    assert!(unaddressable_reason("A1:XFE1").is_some());
    assert!(unaddressable_reason("A1:A1048577").is_some());
}

#[test]
fn dimension_ref_is_extracted() {
    let xml = r#"<worksheet><dimension ref="A1:C4"/><sheetData/></worksheet>"#;
    assert_eq!(dimension_ref(xml).as_deref(), Some("A1:C4"));
    assert_eq!(dimension_ref("<worksheet><sheetData/></worksheet>"), None);
}
