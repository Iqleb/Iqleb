use super::*;

fn layout(raw: &str) -> DialectArgs {
    DialectArgs {
        fixed_widths: Some(raw.to_owned()),
        ..DialectArgs::default()
    }
}

fn field<'a>(error: &'a AppError, name: &str) -> &'a str {
    error.fields.get(name).map(String::as_str).unwrap()
}

#[test]
fn both_layout_forms_reach_the_engine_option() {
    let widths = layout("10,5,8").into_options().unwrap();
    let pairs = layout("1-10,11-15,16-23").into_options().unwrap();
    assert_eq!(widths.fixed_widths, pairs.fixed_widths);
    assert_eq!(
        widths.fixed_widths.unwrap().columns(),
        &[(0, 10), (10, 5), (15, 8)]
    );
}

#[test]
fn no_layout_or_a_blank_one_leaves_the_option_unset() {
    assert!(DialectArgs::default()
        .into_options()
        .unwrap()
        .fixed_widths
        .is_none());
    assert!(layout("  ").into_options().unwrap().fixed_widths.is_none());
}

#[test]
fn a_refused_layout_carries_the_cli_message_and_a_reason_token() {
    let error = layout("10,x,8").into_options().unwrap_err();
    assert_eq!(error.kind, "invalid-fixed-widths");
    assert_eq!(field(&error, "given"), "10,x,8");
    assert_eq!(field(&error, "reason"), "not-a-number");
    assert_eq!(field(&error, "item"), "x");
    assert_eq!(
        error.message,
        iqleb_core::FixedWidths::parse("10,x,8")
            .unwrap_err()
            .to_string()
    );
}

#[test]
fn every_reason_names_its_limit() {
    let columns = vec!["1"; iqleb_core::MAX_FIXED_COLUMNS + 1].join(",");
    let error = layout(&columns).into_options().unwrap_err();
    assert_eq!(field(&error, "reason"), "too-many-columns");
    assert_eq!(
        field(&error, "limit"),
        iqleb_core::MAX_FIXED_COLUMNS.to_string()
    );

    let error = layout("0").into_options().unwrap_err();
    assert_eq!(field(&error, "reason"), "zero");
    let error = layout("5-3").into_options().unwrap_err();
    assert_eq!(field(&error, "reason"), "ends-before-start");
    let error = layout("1-5,3-8").into_options().unwrap_err();
    assert_eq!(field(&error, "reason"), "overlaps");
    let error = layout("10,1-5").into_options().unwrap_err();
    assert_eq!(field(&error, "reason"), "mixed");
    let error = layout("10,,5").into_options().unwrap_err();
    assert_eq!(field(&error, "reason"), "empty-entry");
}

#[test]
fn a_layout_cannot_be_combined_with_a_text_marker() {
    let error = DialectArgs {
        delimiter: Some(";".to_owned()),
        ..layout("10,5")
    }
    .into_options()
    .unwrap_err();
    assert_eq!(error.kind, "invalid-fixed-widths");
    assert_eq!(field(&error, "reason"), "with-markers");
}
