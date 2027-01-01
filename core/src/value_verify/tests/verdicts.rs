use super::support::*;
use super::*;

#[test]
fn an_untouched_staged_file_is_published() {
    for to in TARGETS {
        assert_eq!(run(to, 6, |batch| batch), Ok(()), "{to:?}");
    }
}

#[test]
fn a_flipped_value_is_caught_and_located() {
    for to in TARGETS {
        let message = run(to, 6, next_id_at(3)).unwrap_err();
        assert!(message.contains("column 'id'"), "{message}");
        assert!(message.contains("row 4"), "{message}");
        assert!(message.contains("Nothing was written"), "{message}");
    }
}

#[test]
fn a_swapped_pair_of_rows_is_caught() {
    for to in TARGETS {
        let message = run(to, 6, |batch| {
            let order = Int64Array::from(vec![0, 4, 2, 3, 1, 5]);
            let columns: Vec<ArrayRef> = batch
                .columns()
                .iter()
                .map(|c| arrow::compute::take(c, &order, None).unwrap())
                .collect();
            RecordBatch::try_new(batch.schema(), columns).unwrap()
        })
        .unwrap_err();
        assert!(message.contains("column 'id'"), "{message}");
        assert!(message.contains("row 2"), "{message}");
    }
}

#[test]
fn a_changed_null_is_caught_in_both_directions() {
    for to in TARGETS {
        let filled = run(to, 6, |batch| {
            let names = StringArray::from_iter((0..6).map(|i| Some(format!("n{i}"))));
            with_column(&batch, 1, Arc::new(names), true)
        })
        .unwrap_err();
        assert!(
            filled.contains("column 'name'") && filled.contains("row 3"),
            "{filled}"
        );
        let emptied = run(to, 6, |batch| {
            let names = StringArray::from_iter((0..6).map(|i| (i % 5 != 2).then(String::new)));
            with_column(&batch, 1, Arc::new(names), true)
        })
        .unwrap_err();
        assert!(
            emptied.contains("column 'name'") && emptied.contains("row 1"),
            "{emptied}"
        );
        let blanked = run(to, 6, |batch| {
            let names = StringArray::from_iter(
                (0..6)
                    .map(|i| (i % 5 != 2).then(|| format!("n{i}")))
                    .enumerate()
                    .map(|(i, v)| if i == 2 { Some(String::new()) } else { v }),
            );
            with_column(&batch, 1, Arc::new(names), true)
        })
        .unwrap_err();
        assert!(
            blanked.contains("column 'name'") && blanked.contains("row 3"),
            "{blanked}"
        );
    }
}

#[test]
fn a_changed_type_is_caught_by_name() {
    for to in TARGETS {
        let message = run(to, 6, |batch| {
            let narrowed = Int32Array::from((0..6).collect::<Vec<i32>>());
            with_column(&batch, 0, Arc::new(narrowed), true)
        })
        .unwrap_err();
        assert!(
            message.contains("column 'id' has type Int32?, expected Int64?"),
            "{message}"
        );
    }
}

#[test]
fn a_changed_nullability_is_caught() {
    for to in TARGETS {
        let message = run(to, 6, |batch| {
            let column = batch.column(0).clone();
            with_column(&batch, 0, column, false)
        })
        .unwrap_err();
        assert!(
            message.contains("column 'id' has type Int64, expected Int64?"),
            "{message}"
        );
    }
}

#[test]
fn a_missing_row_and_a_renamed_column_are_caught() {
    for to in TARGETS {
        let message = run(to, 6, |batch| batch.slice(0, 5)).unwrap_err();
        assert!(message.contains("5 row(s), expected 6"), "{message}");
        let message = run(to, 6, |batch| {
            let fields: Vec<Field> = batch
                .schema()
                .fields()
                .iter()
                .enumerate()
                .map(|(i, f)| {
                    if i == 1 {
                        Field::new("label", f.data_type().clone(), true)
                    } else {
                        (**f).clone()
                    }
                })
                .collect();
            RecordBatch::try_new(Arc::new(Schema::new(fields)), batch.columns().to_vec()).unwrap()
        })
        .unwrap_err();
        assert!(
            message.contains("column 2 is named 'label', expected 'name'"),
            "{message}"
        );
        let message = run(to, 6, |batch| batch.project(&[0, 1]).unwrap()).unwrap_err();
        assert!(message.contains("2 column(s), expected 3"), "{message}");
    }
}

#[test]
fn a_cancelled_verification_publishes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.parquet");
    write(&input, OutputFormat::Parquet, &base(6));
    let output = dir.path().join("out.parquet");
    let cancellation = crate::ConversionCancellation::new();
    let handle = cancellation.clone();
    BEFORE_COMPARE.with(|hook| *hook.borrow_mut() = Some(Box::new(move |_| handle.cancel())));
    let options = ConvertOptions {
        verify_values: true,
        ..Default::default()
    };
    let result = crate::convert_with_cancellation(&input, &output, &options, &cancellation, |_| {});
    BEFORE_COMPARE.with(|hook| *hook.borrow_mut() = None);
    assert!(
        matches!(
            result,
            Err(IqlebError::Cancelled {
                stage: "verify",
                ..
            })
        ),
        "{result:?}"
    );
    assert!(!output.exists());
}
