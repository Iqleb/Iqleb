use super::*;

fn pdf(json: &str) -> PdfArgs {
    serde_json::from_str(json).unwrap()
}

#[test]
fn pdf_args_deserialize_from_what_the_webview_sends() {
    let opts = pdf(r#"{"pageSize":"letter","marginMm":12,"allFrames":false}"#)
        .into_options()
        .unwrap();
    assert_eq!(opts.page_size(), PdfPageSize::Letter);
    assert_eq!(opts.margin_mm(), 12);
}

#[test]
fn absent_pdf_args_are_the_engines_defaults() {
    let opts = pdf("{}").into_options().unwrap();
    assert_eq!(opts.page_size(), PdfPageSize::Original);
    assert_eq!(opts.margin_mm(), 0);
    assert_eq!(pdf(r#"{"pageSize":""}"#).into_options().unwrap(), opts);
}

#[test]
fn pdf_args_outside_the_engines_range_are_rejected() {
    assert!(pdf(r#"{"pageSize":"tabloid"}"#).into_options().is_err());
    assert!(pdf(r#"{"marginMm":51}"#).into_options().is_err());
}

#[test]
fn all_frames_selects_every_frame_only_for_a_pdf_target() {
    let every = pdf(r#"{"allFrames":true}"#);
    assert_eq!(
        every.selector(OutputFormat::Pdf, None),
        Some(SheetSelector::All)
    );
    assert_eq!(
        every.selector(OutputFormat::Png, Some("2".into())),
        parse_sheet(Some("2".into()))
    );
    assert_eq!(
        pdf("{}").selector(OutputFormat::Pdf, Some("1".into())),
        parse_sheet(Some("1".into()))
    );
}

#[test]
fn table_options_deserialize_from_what_the_webview_sends() {
    let opts = pdf(r#"{"orientation":"landscape","repeatHeader":false,"allSheets":true}"#)
        .into_options()
        .unwrap();
    assert_eq!(opts.orientation(), PdfOrientation::Landscape);
    assert!(!opts.repeat_header());
}

#[test]
fn absent_table_options_are_automatic_orientation_with_a_repeated_header() {
    let opts = pdf("{}").into_options().unwrap();
    assert_eq!(opts.orientation(), PdfOrientation::Auto);
    assert!(opts.repeat_header());
    assert_eq!(pdf(r#"{"orientation":""}"#).into_options().unwrap(), opts);
}

#[test]
fn an_unknown_orientation_is_rejected() {
    assert!(pdf(r#"{"orientation":"sideways"}"#).into_options().is_err());
}

#[test]
fn all_sheets_selects_every_sheet_only_for_a_pdf_target() {
    let every = pdf(r#"{"allSheets":true}"#);
    assert_eq!(
        every.selector(OutputFormat::Pdf, Some("Beta".into())),
        Some(SheetSelector::All)
    );
    assert_eq!(
        every.selector(OutputFormat::Csv, Some("Beta".into())),
        parse_sheet(Some("Beta".into()))
    );
}
