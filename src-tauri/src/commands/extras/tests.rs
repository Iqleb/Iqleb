use serde_json::{json, Value};

use super::*;

fn extras(value: Value) -> ConvertExtras {
    serde_json::from_value(value).unwrap()
}

fn rejected(value: Value) -> bool {
    serde_json::from_value::<ConvertExtras>(value).is_err()
}

fn to(to: OutputFormat) -> ConvertOptions {
    ConvertOptions {
        to,
        ..Default::default()
    }
}

fn applied(value: Value, target: OutputFormat) -> ConvertOptions {
    extras(value).apply(to(target)).unwrap()
}

fn refusal(value: Value, target: OutputFormat) -> AppError {
    extras(value).apply(to(target)).unwrap_err()
}

#[test]
fn absent_fields_leave_the_request_exactly_as_it_was() {
    let today = ConvertOptions {
        to: OutputFormat::Csv,
        row_group_size: 4_096,
        parquet_jobs: Some(3),
        ..Default::default()
    };
    let expected = format!("{today:?}");
    for unchanged in [
        ConvertExtras::default(),
        extras(json!({})),
        extras(json!({ "columnTypes": [] })),
        extras(json!({ "futureField": 1 })),
        extras(json!({
            "failOnLoss": null,
            "verification": null,
            "slideDpi": null,
            "archiveLevel": null,
            "columnTypes": null,
        })),
    ] {
        let after = unchanged.apply(today.clone()).unwrap();
        assert_eq!(format!("{after:?}"), expected);
    }
}

#[test]
fn fail_on_loss_reaches_the_engine_options() {
    assert!(applied(json!({ "failOnLoss": true }), OutputFormat::Csv).fail_on_loss);
    assert!(!applied(json!({ "failOnLoss": false }), OutputFormat::Csv).fail_on_loss);
}

#[test]
fn count_verification_leaves_the_route_check_to_publishing() {
    let options = applied(json!({ "verification": "counts" }), OutputFormat::Csv);
    assert!(!options.verify_structure);
    assert!(!options.verify_values);
}

#[test]
fn value_verification_sets_only_the_value_check() {
    for target in [OutputFormat::Parquet, OutputFormat::Arrow] {
        let options = applied(json!({ "verification": "values" }), target);
        assert!(options.verify_values, "{target:?}");
        assert!(!options.verify_structure, "{target:?}");
    }
}

#[test]
fn value_verification_is_refused_for_other_targets() {
    let err = refusal(json!({ "verification": "values" }), OutputFormat::Csv);
    assert_eq!(err.kind, "internal");
    assert!(err.message.contains("Parquet"), "{}", err.message);
}

#[test]
fn an_unknown_verification_level_is_rejected() {
    for level in ["", "all", "Counts"] {
        assert!(rejected(json!({ "verification": level })), "{level:?}");
    }
}

#[test]
fn slide_dpi_within_the_engine_range_reaches_the_engine_options() {
    for dpi in [MIN_SLIDE_DPI, 144, MAX_SLIDE_DPI] {
        assert_eq!(
            applied(json!({ "slideDpi": dpi }), OutputFormat::Png).slide_dpi,
            Some(dpi)
        );
    }
}

#[test]
fn slide_dpi_outside_the_engine_range_is_refused() {
    for dpi in [0, MIN_SLIDE_DPI - 1, MAX_SLIDE_DPI + 1] {
        let err = refusal(json!({ "slideDpi": dpi }), OutputFormat::Png);
        assert_eq!(err.kind, "internal", "{dpi}");
        assert!(err.message.contains(&dpi.to_string()), "{}", err.message);
    }
    assert!(rejected(json!({ "slideDpi": -1 })));
}

#[test]
fn archive_level_reaches_the_engine_options() {
    assert_eq!(
        applied(json!({ "archiveLevel": 9 }), OutputFormat::Csv).archive_level,
        Some(9)
    );
    assert!(rejected(json!({ "archiveLevel": "9" })));
}

#[test]
fn an_archive_level_outside_the_range_of_the_target_is_refused() {
    let mut ranged = 0;
    for target in OutputFormat::ALL {
        let Some(range) = iqleb_formats::archive_level_range(target) else {
            assert_eq!(
                applied(json!({ "archiveLevel": 99 }), target).archive_level,
                Some(99),
                "{target:?}"
            );
            continue;
        };
        ranged += 1;
        for level in [range.min, range.default, range.max] {
            assert_eq!(
                applied(json!({ "archiveLevel": level }), target).archive_level,
                Some(level),
                "{target:?}"
            );
        }
        for level in range.min.checked_sub(1).into_iter().chain([range.max + 1]) {
            let err = refusal(json!({ "archiveLevel": level }), target);
            assert_eq!(err.kind, "internal", "{target:?} {level}");
            assert!(err.message.contains(&level.to_string()), "{}", err.message);
            assert!(err.message.contains(target.token()), "{}", err.message);
        }
    }
    assert!(ranged >= 10);
}

#[test]
fn column_types_are_refused_where_they_are_not_wired() {
    let err = refusal(
        json!({ "columnTypes": [
            { "name": "id", "readAs": "int64" },
            { "name": "when", "readAs": "timestamp" },
        ] }),
        OutputFormat::Parquet,
    );
    assert_eq!(err.kind, "not-yet-supported");
    assert_eq!(err.fields["option"], "columnTypes");
    assert_eq!(err.fields["column"], "id");
}

#[test]
fn every_read_as_name_maps_to_its_engine_type() {
    for (name, expected) in [
        ("text", ColumnType::Text),
        ("int64", ColumnType::Int64),
        ("float64", ColumnType::Float64),
        ("boolean", ColumnType::Boolean),
        ("date32", ColumnType::Date32),
        ("timestamp", ColumnType::Timestamp),
    ] {
        let read_as: ReadAs = serde_json::from_value(json!(name)).unwrap();
        assert_eq!(read_as.column_type(), expected, "{name}");
    }
}

#[test]
fn malformed_column_types_are_rejected_before_the_refusal() {
    for columns in [
        json!([{ "name": "id", "readAs": "integer" }]),
        json!([{ "name": "id" }]),
        json!([{ "readAs": "text" }]),
    ] {
        assert!(rejected(json!({ "columnTypes": columns })), "{columns}");
    }
    for columns in [
        json!([{ "name": "", "readAs": "text" }]),
        json!([
            { "name": "id", "readAs": "text" },
            { "name": "id", "readAs": "int64" },
        ]),
    ] {
        let err = refusal(json!({ "columnTypes": columns }), OutputFormat::Csv);
        assert_eq!(err.kind, "internal", "{err:?}");
    }
}

#[test]
fn saving_rides_the_extras_and_is_taken_once() {
    let known = crate::known_folders::KnownFolders::default();
    let mut carried = Some(extras(
        json!({ "saving": { "folder": "relative", "onExisting": "replace" } }),
    ));
    let refused = ConvertExtras::take_saving(&mut carried)
        .planned(&known)
        .unwrap_err();
    assert_eq!(refused.kind, "forbidden");
    assert!(ConvertExtras::take_saving(&mut carried)
        .planned(&known)
        .is_ok());
    assert!(ConvertExtras::take_saving(&mut None)
        .planned(&known)
        .is_ok());
    assert!(rejected(json!({ "saving": { "onExisting": "overwrite" } })));
}

#[test]
fn a_split_reaches_the_engine_only_for_a_workbook() {
    let by_column = json!({ "split": { "by": "column", "column": "city" } });
    let by_rows = json!({ "split": { "by": "rows" } });
    assert_eq!(
        applied(by_column.clone(), OutputFormat::Xlsx).split,
        Some(TableSplit::Column("city".to_owned()))
    );
    assert_eq!(
        applied(by_rows, OutputFormat::Xlsx).split,
        Some(TableSplit::Rows(NonZeroU32::MAX))
    );
    assert_eq!(
        refusal(by_column.clone(), OutputFormat::Ods).kind,
        "internal"
    );
    let for_csv = extras(by_column).for_target(OutputFormat::Csv);
    let options = for_csv.apply(to(OutputFormat::Csv)).unwrap();
    assert_eq!(options.split, None);
    assert!(rejected(json!({ "split": { "by": "column" } })));
}
