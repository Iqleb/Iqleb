use super::*;

#[test]
fn builtin_ids_14_through_22_are_dates_and_times() {
    for id in 14..=17 {
        assert_eq!(
            builtin_classification(id),
            Classification::DateOnly,
            "id {id}"
        );
    }
    for id in 18..=22 {
        assert_eq!(
            builtin_classification(id),
            Classification::DateTime,
            "id {id}"
        );
    }
}

#[test]
fn custom_formats_without_a_time_part_are_date_only() {
    for code in [
        "yyyy-mm-dd",
        "d-mmm-yy",
        "mm-dd-yy",
        "[$-409]mmmm d\\, yyyy",
        "yyyy\"h\"mm;@",
    ] {
        assert_eq!(
            classify_custom_format(code),
            Classification::DateOnly,
            "{code}"
        );
    }
    for code in [
        "h:mm:ss",
        "yyyy-mm-dd hh:mm",
        "hh:mm AM/PM",
        "d-mmm-yy h:mm",
        "mm:ss",
    ] {
        assert_eq!(
            classify_custom_format(code),
            Classification::DateTime,
            "{code}"
        );
    }
    assert_eq!(classify_custom_format("[h]:mm"), Classification::TimeDelta);
    assert_eq!(classify_custom_format("0.00"), Classification::Other);
}

#[test]
fn builtin_id_46_is_timedelta_not_datetime() {
    assert_eq!(builtin_classification(46), Classification::TimeDelta);
    assert_eq!(builtin_classification(45), Classification::DateTime);
    assert_eq!(builtin_classification(47), Classification::DateTime);
}

#[test]
fn east_asian_builtin_ids_are_datetime() {
    for id in (27..=36).chain(50..=58) {
        assert_eq!(
            builtin_classification(id),
            Classification::DateTime,
            "id {id}"
        );
    }
}

#[test]
fn thai_builtin_ids_follow_their_latin_counterparts() {
    for id in [71, 72, 73, 74, 81] {
        assert_eq!(
            builtin_classification(id),
            Classification::DateOnly,
            "id {id}"
        );
    }
    for id in [75, 76, 77, 78, 80] {
        assert_eq!(
            builtin_classification(id),
            Classification::DateTime,
            "id {id}"
        );
    }
    assert_eq!(builtin_classification(79), Classification::TimeDelta);
    for id in [59, 60, 62, 67, 70, 82] {
        assert_eq!(builtin_classification(id), Classification::Other, "id {id}");
    }
}

#[test]
fn era_and_weekday_tokens_are_date_tokens() {
    for code in [
        "aaa",
        "aaaa",
        "e",
        "ee",
        "gg",
        "ggg",
        "A/P",
        "[$-411]ggge",
        "[Red]aaa",
    ] {
        assert_eq!(
            classify_custom_format(code),
            Classification::DateOnly,
            "{code}"
        );
    }
}

#[test]
fn hidden_or_numeric_era_letters_stay_other() {
    for code in [
        "0 \"gg\"",
        "[Red]0.00",
        "\\e0",
        "0.00E+00",
        "0.0e-0",
        "General",
        "[$-409]General",
        "[>=100]0;0",
        "g0",
        "aa0",
        "0 aaa",
        "#,##0 e",
        "aaa0",
        "0A/P",
    ] {
        assert_eq!(
            classify_custom_format(code),
            Classification::Other,
            "{code}"
        );
    }
}

#[test]
fn ordinary_builtin_ids_are_other() {
    for id in [0, 1, 2, 3, 4, 9, 10, 11, 37, 49] {
        assert_eq!(builtin_classification(id), Classification::Other, "id {id}");
    }
}

#[test]
fn unknown_ids_including_custom_range_are_other() {
    assert_eq!(builtin_classification(164), Classification::Other);
    assert_eq!(builtin_classification(9_999), Classification::Other);
}

#[test]
fn iso_date_codes_are_datetime() {
    assert_eq!(detect_custom_format("yyyy-mm-dd"), Classification::DateTime);
    assert_eq!(
        detect_custom_format("yyyy-mm-dd hh:mm:ss"),
        Classification::DateTime
    );
    assert_eq!(detect_custom_format("dd/mm/yyyy"), Classification::DateTime);
}

#[test]
fn bracketed_duration_is_timedelta() {
    assert_eq!(detect_custom_format("[h]:mm:ss"), Classification::TimeDelta);
    assert_eq!(detect_custom_format("[hh]:mm"), Classification::TimeDelta);
    assert_eq!(detect_custom_format("[mm]:ss"), Classification::TimeDelta);
    assert_eq!(detect_custom_format("[ss]"), Classification::TimeDelta);
}

#[test]
fn plain_numeric_codes_are_other() {
    assert_eq!(detect_custom_format("#,##0.00"), Classification::Other);
    assert_eq!(detect_custom_format("0.00%"), Classification::Other);
    assert_eq!(detect_custom_format("$#,##0.00"), Classification::Other);
    assert_eq!(detect_custom_format("@"), Classification::Other);
    assert_eq!(detect_custom_format("General"), Classification::Other);
}

#[test]
fn a_non_duration_bracket_does_not_trip_timedelta() {
    assert_eq!(detect_custom_format("[Red]0.00"), Classification::Other);
    assert_eq!(
        detect_custom_format("[$-409]General"),
        Classification::Other
    );
    assert_eq!(
        detect_custom_format("[$-409]yyyy-mm-dd"),
        Classification::DateTime
    );
}

#[test]
fn a_quoted_literal_hides_date_looking_letters() {
    let code = "\"Qty: \"0";
    assert_eq!(detect_custom_format(code), Classification::Other);
    assert_eq!(detect_custom_format("\"[h]\"0"), Classification::Other);
}

#[test]
fn a_fill_character_hides_date_looking_letters() {
    for code in ["0*m", "0*s", "0*d", "0*h", "0*y", "0*x", "0_m"] {
        assert_eq!(detect_custom_format(code), Classification::Other, "{code}");
    }
    assert_eq!(detect_custom_format("0*-yyyy"), Classification::DateTime);
}

#[test]
fn only_the_first_section_decides() {
    assert_eq!(detect_custom_format("0.00;\"yyyy\""), Classification::Other);
    assert_eq!(
        detect_custom_format("yyyy-mm-dd;@"),
        Classification::DateTime
    );
}

fn styles_xml(num_fmts: &str, cell_xfs: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <numFmts count="1">{num_fmts}</numFmts>
  <cellStyleXfs count="1"><xf numFmtId="14" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>
  <cellXfs count="3">{cell_xfs}</cellXfs>
</styleSheet>"#
    )
}

#[test]
fn cell_xfs_are_indexed_in_document_order() {
    let xml = styles_xml(
        r#"<numFmt numFmtId="164" formatCode="yyyy-mm-dd"/>"#,
        r#"<xf numFmtId="0" fontId="0" fillId="0" borderId="0"/>
               <xf numFmtId="164" fontId="0" fillId="0" borderId="0"/>
               <xf numFmtId="46" fontId="0" fillId="0" borderId="0"/>"#,
    );
    let table = parse_styles_xml(xml.as_bytes()).unwrap();
    assert_eq!(
        table,
        vec![
            Classification::Other,
            Classification::DateOnly,
            Classification::TimeDelta,
        ]
    );
}

#[test]
fn cell_style_xfs_entries_are_not_counted() {
    let xml = styles_xml(
        "",
        r#"<xf numFmtId="0" fontId="0" fillId="0" borderId="0"/>"#,
    );
    let table = parse_styles_xml(xml.as_bytes()).unwrap();
    assert_eq!(table, vec![Classification::Other]);
}

#[test]
fn xf_with_child_elements_is_still_classified() {
    let xml = styles_xml(
        "",
        r#"<xf numFmtId="14" fontId="0" fillId="0" borderId="0"><alignment horizontal="center"/></xf>"#,
    );
    let table = parse_styles_xml(xml.as_bytes()).unwrap();
    assert_eq!(table, vec![Classification::DateOnly]);
}

#[test]
fn a_namespace_prefixed_stylesheet_classifies_like_an_unprefixed_one() {
    let xml = r#"<x:styleSheet xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><x:numFmts count="1"><x:numFmt numFmtId="164" formatCode="yyyy-mm-dd"/></x:numFmts><x:cellStyleXfs count="1"><x:xf numFmtId="14"/></x:cellStyleXfs><x:cellXfs count="3"><x:xf numFmtId="0"/><x:xf numFmtId="164"><x:alignment horizontal="center"/></x:xf><x:xf numFmtId="46"/></x:cellXfs></x:styleSheet>"#;
    assert_eq!(
        parse_styles_xml(xml.as_bytes()).unwrap(),
        vec![
            Classification::Other,
            Classification::DateOnly,
            Classification::TimeDelta,
        ]
    );
}

#[test]
fn an_explicit_numfmts_redefinition_overrides_the_builtin_table() {
    let xml = styles_xml(
        r#"<numFmt numFmtId="46" formatCode="0.00"/>"#,
        r#"<xf numFmtId="46" fontId="0" fillId="0" borderId="0"/>"#,
    );
    let table = parse_styles_xml(xml.as_bytes()).unwrap();
    assert_eq!(table, vec![Classification::Other]);
}

#[test]
fn a_missing_or_malformed_numfmtid_falls_back_to_other() {
    let xml = styles_xml("", r#"<xf fontId="0" fillId="0" borderId="0"/>"#);
    let table = parse_styles_xml(xml.as_bytes()).unwrap();
    assert_eq!(table, vec![Classification::Other]);
}

#[test]
fn unparseable_xml_yields_an_error() {
    assert!(parse_styles_xml(&b"not xml at all"[..]).is_err());
    assert!(parse_styles_xml(&b""[..]).is_err());
}

#[test]
fn classification_at_defaults_to_other_out_of_range() {
    let table = vec![Classification::DateTime, Classification::TimeDelta];
    assert_eq!(classification_at(&table, Some(0)), Classification::DateTime);
    assert_eq!(
        classification_at(&table, Some(1)),
        Classification::TimeDelta
    );
    assert_eq!(classification_at(&table, Some(5)), Classification::Other);
    assert_eq!(classification_at(&table, None), Classification::Other);
}

fn padded(code: &str, value: f64) -> Option<String> {
    match classify_custom_format(code) {
        Classification::ZeroPadded(padding) => padding.padded(value),
        _ => None,
    }
}

#[test]
fn a_zero_padding_format_pads_only_a_whole_number_shorter_than_it() {
    for code in [
        "00000",
        "#00000",
        "[Red]00000",
        "[$-409]00000",
        "00000;@",
        "00000;-0;0",
    ] {
        assert_eq!(padded(code, 123.0).as_deref(), Some("00123"), "{code}");
        assert_eq!(padded(code, 12345.0), None, "{code}");
        assert_eq!(padded(code, 123.5), None, "{code}");
    }
    assert_eq!(padded("00", 7.0).as_deref(), Some("07"));
}

#[test]
fn a_format_that_shows_more_than_padding_leaves_the_number() {
    for code in [
        "0",
        "#",
        "0000.00",
        "0,000",
        "000-00-0000",
        "00000-0000",
        "00%",
        "[<=99999]00000",
        "[DBNum1]00000",
        "\"A\"00000",
        "General",
    ] {
        assert_eq!(
            classify_custom_format(code),
            Classification::Other,
            "{code}"
        );
    }
}

#[test]
fn later_sections_decide_for_zero_and_negative_numbers() {
    assert_eq!(padded("000", -7.0).as_deref(), Some("-007"));
    assert_eq!(padded("000", 0.0).as_deref(), Some("000"));
    assert_eq!(padded("000", -0.0).as_deref(), Some("000"));
    assert_eq!(padded("000;(0)", -7.0), None);
    assert_eq!(padded("000;(0)", 0.0).as_deref(), Some("000"));
    assert_eq!(padded("000;-0;\"none\"", 0.0), None);
}

#[test]
fn padding_stops_at_32_digits_and_at_two_to_the_53() {
    assert_eq!(
        padded(&"0".repeat(32), 1.0),
        Some(format!("{}1", "0".repeat(31)))
    );
    assert_eq!(padded(&"0".repeat(33), 1.0), None);
    let last = 9_007_199_254_740_992.0;
    let zeros = "0".repeat(20);
    assert_eq!(
        padded(&zeros, last).as_deref(),
        Some("00009007199254740992")
    );
    assert_eq!(padded(&zeros, last + 2.0), None);
    assert_eq!(padded(&zeros, f64::INFINITY), None);
}
