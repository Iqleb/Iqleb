use super::support::*;
use iqleb_core::{sheet_names, sheets, SheetKind};

#[test]
fn a_shared_strings_part_with_another_name_is_followed_through_its_relationship() {
    assert_follows(
        "strings",
        Layout {
            strings_target: Some("strings.xml"),
            strings: "xl/strings.xml",
            ..CONVENTIONAL
        },
    );
}

#[test]
fn a_styles_part_with_another_name_is_followed_through_its_relationship() {
    assert_follows(
        "styles",
        Layout {
            styles_target: Some("theme/fmt.xml"),
            styles: "xl/theme/fmt.xml",
            ..CONVENTIONAL
        },
    );
}

#[test]
fn a_workbook_part_with_another_name_is_followed_through_the_package_relationship() {
    for (name, office) in [("book", "xl/book.xml"), ("slash", "/xl/book.xml")] {
        assert_follows(
            name,
            Layout {
                office,
                workbook: "xl/book.xml",
                ..CONVENTIONAL
            },
        );
    }
}

#[test]
fn a_workbook_part_outside_xl_takes_its_own_directory_for_its_relationships() {
    assert_follows(
        "root_book",
        Layout {
            office: "book.xml",
            workbook: "book.xml",
            strings_target: Some("parts/strings.xml"),
            strings: "parts/strings.xml",
            styles_target: Some("/parts/fmt.xml"),
            styles: "parts/fmt.xml",
            quirks: Quirks::default(),
        },
    );
}

#[test]
fn the_sheet_listing_reads_the_relationships_of_a_renamed_workbook_part() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout {
        office: "xl/book.xml",
        workbook: "xl/book.xml",
        quirks: Quirks {
            chart_sheet: true,
            ..Quirks::default()
        },
        ..CONVENTIONAL
    };
    let book = write_layout(dir.path(), "chart", &layout, false);
    let kinds: Vec<_> = sheets(&book)
        .unwrap()
        .into_iter()
        .map(|s| (s.name, s.kind))
        .collect();
    assert_eq!(
        kinds,
        [
            ("S".to_owned(), SheetKind::Worksheet),
            ("C".to_owned(), SheetKind::Chart)
        ]
    );
}

#[test]
fn the_date_system_of_a_renamed_workbook_part_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout {
        office: "xl/book.xml",
        workbook: "xl/book.xml",
        quirks: Quirks {
            date1904: true,
            ..Quirks::default()
        },
        ..CONVENTIONAL
    };
    let book = write_layout(dir.path(), "epoch", &layout, false);
    assert_eq!(
        convert_to_csv_result(&book).unwrap().replace("\r\n", "\n"),
        "when,name\n2028-01-16,val\n"
    );
}

#[test]
fn a_package_relationship_naming_a_missing_workbook_part_is_read_by_the_streaming_reader() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout {
        office: "xl/nowhere.xml",
        styles_target: Some("styles.xml"),
        quirks: Quirks {
            fractional_time: true,
            ..Quirks::default()
        },
        ..CONVENTIONAL
    };
    let book = write_layout(dir.path(), "nowhere", &layout, false);
    let csv = convert_to_csv_result(&book).unwrap().replace("\r\n", "\n");
    assert_eq!(csv, "when,name\n2024-01-01T01:00:00,val\n");
    assert_eq!(sheet_names(&book).unwrap(), ["S"]);
}

#[test]
fn the_dimension_pre_flight_measures_a_sheet_of_a_renamed_workbook_part() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout {
        office: "xl/book.xml",
        workbook: "xl/book.xml",
        ..CONVENTIONAL
    };
    let book = write_layout(dir.path(), "far", &layout, true);
    let error = convert_to_csv_result(&book).unwrap_err();
    assert_eq!(error.kind(), "needs-memory", "{error}");
}
