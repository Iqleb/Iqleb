use super::support::*;
use iqleb_core::inspect;

#[test]
fn declared_zip_expansion_is_rejected() {
    let name = "zip64_uncompressed_max";
    assert_eq!(
        outcome(&seed("zip_expansion", name), "xlsx", name),
        Some("decompression-bomb"),
        "{name} should be refused by the zip pre-flight on every machine"
    );
}

#[test]
fn declared_cell_counts_are_rejected() {
    assert_eq!(
        outcome(
            &seed("excel_dimensions", "ods_repeat_u64_max"),
            "ods",
            "ods"
        ),
        Some("needs-memory"),
        "an interior number-rows-repeated run must be counted"
    );
}

#[test]
fn a_declared_maximum_dimension_no_longer_gates_an_xlsx_sheet() {
    let case = place(&seed("excel_dimensions", "max_dimension"), "xlsx");
    let info = inspect(&case.path, None)
        .expect("a declared <dimension> must not gate an .xlsx sheet any more");
    assert_eq!(info.row_count, Some(1));
}

#[test]
fn a_trailing_repeat_run_is_not_a_bomb() {
    let kind = outcome(
        &seed("excel_dimensions", "ods_trailing_repeat"),
        "ods",
        "ods_trailing_repeat",
    );
    assert_ne!(
        kind,
        Some("needs-memory"),
        "trailing empties are trimmed by calamine, not materialised"
    );
}

#[test]
fn archives_and_bytes_that_hold_no_workbook_are_refused_as_invalid_data() {
    for name in ["empty_zip_eocd_only", "not_a_zip", "two_eocd_signatures"] {
        let kind = outcome(&seed("zip_expansion", name), "xlsx", name);
        assert_eq!(kind, Some("invalid-data"), "zip_expansion/{name}");
    }
}

#[test]
fn archives_that_cannot_be_opened_are_refused_as_invalid_data() {
    let cases = [
        ("zip_expansion", "eocd_truncated"),
        ("zip_expansion", "sentinel_without_zip64"),
        ("zip_expansion", "zip64_locator_past_eof"),
        ("zip_expansion", "zip64_record_count_max"),
        ("zip_expansion", "central_extra_len_max"),
        ("zip_expansion", "central_name_len_max"),
        ("zip_expansion", "central_comment_len_max"),
        ("zip_expansion", "eocd_comment_overruns"),
        ("zip_expansion", "record_count_padded"),
        ("zip_expansion", "cd_offset_misaligned"),
        ("excel_dimensions", "truncated_zip"),
    ];
    for (target, name) in cases {
        let kind = outcome(&seed(target, name), "xlsx", name);
        assert_eq!(kind, Some("invalid-data"), "{target}/{name}");
    }
}

#[test]
fn unparseable_archives_fall_through_rather_than_being_rejected() {
    let cases = [
        (
            "excel_dimensions",
            "unterminated_dimension_tag",
            "invalid-data",
        ),
        (
            "excel_dimensions",
            "ods_unterminated_table_tag",
            "read-failed",
        ),
    ];
    for (target, name, expected) in cases {
        let kind = outcome(&seed(target, name), "xlsx", name);
        assert_eq!(
            kind,
            Some(expected),
            "{target}/{name}: expected to fall through the guards to the reader and \
             fail there; a `decompression-bomb`/`needs-memory` means a corrupt \
             archive was rejected as oversized, and anything else means the \
             pass-through path changed shape"
        );
    }
}

#[test]
fn a_malformed_dimension_no_longer_prevents_an_xlsx_read() {
    for name in [
        "garbage_dimension",
        "empty_dimension_ref",
        "dimension_row_zero",
        "multibyte_attrs",
    ] {
        let case = place(&seed("excel_dimensions", name), "xlsx");
        let info = inspect(&case.path, None).unwrap_or_else(|e| {
            panic!("{name}: a garbage <dimension> must not prevent the read, got {e}")
        });
        assert_eq!(info.row_count, Some(1), "{name}");
    }
}

#[test]
fn a_sentinel_with_an_unusable_zip64_field_still_declares_four_gib() {
    for name in ["zip64_extra_truncated", "zip64_extra_zero_len"] {
        let kind = outcome(&seed("zip_expansion", name), "xlsx", name);
        assert!(
            matches!(kind, Some("decompression-bomb" | "invalid-data")),
            "{name}: a 0xFFFFFFFF sentinel with no usable override must be either \
             rejected by the current budget or passed to the reader, got {kind:?}"
        );
    }
}

#[test]
fn ods_repeat_runs_saturate_without_false_rejection() {
    for name in [
        "ods_unterminated_table_tag",
        "ods_no_table_name",
        "ods_repeat_not_a_number",
        "ods_multibyte",
        "ods_nested_table_marker",
        "ods_many_tables",
    ] {
        let kind = outcome(&seed("excel_dimensions", name), "ods", name);
        assert_ne!(
            kind,
            Some("needs-memory"),
            "{name}: an unparseable .ods must fall through, not be refused"
        );
    }
    assert_eq!(
        outcome(
            &seed("excel_dimensions", "ods_repeat_u64_max"),
            "ods",
            "max"
        ),
        Some("needs-memory")
    );
}

fn sheet_declaring(dim: &str) -> String {
    format!(
        r#"<worksheet><dimension ref="{dim}"/><sheetData>
           <row r="1"><c r="A1" t="inlineStr"><is><t>id</t></is></c></row>
           </sheetData></worksheet>"#
    )
}

fn sheet_spanning(declared: &str, far_cell: &str, far_row: u32) -> String {
    format!(
        r#"<worksheet>{declared}<sheetData>
           <row r="1"><c r="A1" t="inlineStr"><is><t>id</t></is></c></row>
           <row r="{far_row}"><c r="{far_cell}"><v>2</v></c></row>
           </sheetData></worksheet>"#
    )
}

#[test]
fn an_absurd_but_evaluable_dimension_ref_no_longer_gates_an_xlsx_read() {
    for name in ["dimension_column_13_letters", "dimension_row_19_digits"] {
        let case = place(&seed("excel_dimensions", name), "xlsx");
        let info = inspect(&case.path, None).unwrap_or_else(|e| {
            panic!("{name}: an absurd <dimension> must not gate the read, got {e}")
        });
        assert_eq!(info.row_count, Some(1), "{name}");
    }
}

#[test]
fn an_absurd_dimension_ref_no_longer_reaches_calamines_arithmetic() {
    for dim in [
        "A1:ZZZZZZZZZZZZZZ1".to_string(),
        format!("A1:B{}", "9".repeat(20)),
        "AAAAAAA1:AAAAAAA5".to_string(),
        "C5:A1".to_string(),
    ] {
        let bytes = workbook(&sheet_declaring(&dim));
        let case = place(&bytes, "xlsx");
        let info = inspect(&case.path, None)
            .unwrap_or_else(|e| panic!("ref {dim}: must not gate the read any more, got {e}"));
        assert_eq!(
            info.row_count,
            Some(0),
            "ref {dim}: header only, no data rows"
        );
    }
}

#[test]
fn a_sheet_whose_cells_span_opposite_corners_reads_without_densifying() {
    for (label, declared) in [
        ("no dimension at all", ""),
        ("an understated dimension", r#"<dimension ref="A1:A2"/>"#),
    ] {
        let bytes = workbook(&sheet_spanning(declared, "XFD20000", 20_000));
        let case = place(&bytes, "xlsx");
        let info = inspect(&case.path, None).unwrap_or_else(|e| {
            panic!("{label}: two far-apart cells must read, not be refused or hang, got {e}")
        });
        assert_eq!(info.row_count, Some(19_999), "{label}");
    }
}

#[test]
fn a_sheet_with_no_dimension_and_a_modest_span_still_reads() {
    let bytes = workbook(&sheet_spanning("", "CV5000", 5_000));
    assert_eq!(
        outcome(&bytes, "xlsx", "modest span"),
        None,
        "100 columns × 5,000 rows is far under the ceiling and must still read"
    );
}
