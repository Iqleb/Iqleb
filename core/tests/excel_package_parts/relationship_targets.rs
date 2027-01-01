use super::support::*;

#[test]
fn related_part_targets_with_dot_segments_resolve_against_the_workbook_directory() {
    for (index, (strings_target, styles_target)) in [
        ("../xl/strings.xml", "./fmt.xml"),
        ("/xl/strings.xml", "x/../fmt.xml"),
    ]
    .into_iter()
    .enumerate()
    {
        assert_follows(
            &format!("dots{index}"),
            Layout {
                strings_target: Some(strings_target),
                strings: "xl/strings.xml",
                styles_target: Some(styles_target),
                styles: "xl/fmt.xml",
                ..CONVENTIONAL
            },
        );
    }
}

#[test]
fn related_part_targets_that_leave_the_package_are_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let escapes = [
        (
            "strings",
            Layout {
                strings_target: Some("../../x.xml"),
                ..CONVENTIONAL
            },
            "../../x.xml",
            "rId2",
        ),
        (
            "styles",
            Layout {
                styles_target: Some("../../../x.xml"),
                ..CONVENTIONAL
            },
            "../../../x.xml",
            "rId3",
        ),
        (
            "office",
            Layout {
                office: "../x.xml",
                ..CONVENTIONAL
            },
            "../x.xml",
            "rId1",
        ),
    ];
    for (name, layout, target, id) in escapes {
        let book = write_layout(dir.path(), name, &layout, false);
        let error = convert_to_csv_result(&book).unwrap_err();
        assert_eq!(error.kind(), "read-failed", "{name}");
        let message = error.to_string();
        assert!(message.contains(target), "{name}: {message}");
        assert!(message.contains(id), "{name}: {message}");
    }
}

#[test]
fn a_missing_relationship_falls_back_to_the_conventional_part_names() {
    assert_follows(
        "no_rels",
        Layout {
            strings_target: None,
            styles_target: None,
            ..CONVENTIONAL
        },
    );
}

#[test]
fn a_relationship_naming_a_missing_part_falls_back_to_the_conventional_name() {
    for (name, layout) in [
        (
            "dangling_office",
            Layout {
                office: "xl/gone.xml",
                ..CONVENTIONAL
            },
        ),
        (
            "dangling_parts",
            Layout {
                strings_target: Some("gone.xml"),
                styles_target: Some("gone.xml"),
                ..CONVENTIONAL
            },
        ),
    ] {
        assert_follows(name, layout);
    }
}

#[test]
fn the_first_styles_relationship_is_the_one_followed() {
    assert_follows(
        "later",
        Layout {
            quirks: Quirks {
                later_styles: true,
                ..Quirks::default()
            },
            ..CONVENTIONAL
        },
    );
}

#[test]
fn a_relationship_type_that_only_starts_like_styles_is_not_the_styles_part() {
    assert_follows(
        "decoy",
        Layout {
            quirks: Quirks {
                decoy_styles: true,
                ..Quirks::default()
            },
            ..CONVENTIONAL
        },
    );
}
