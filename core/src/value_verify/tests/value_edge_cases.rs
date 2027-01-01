use super::support::*;
use super::*;

#[test]
fn signed_zero_is_distinguished() {
    for to in TARGETS {
        let message = run(to, 6, |batch| {
            let scores = Float64Array::from_iter(
                (0..6).map(|i| Some(if i == 0 { -0.0 } else { i as f64 / 4.0 })),
            );
            with_column(&batch, 2, Arc::new(scores), true)
        })
        .unwrap_err();
        assert!(
            message.contains("column 'score'") && message.contains("row 1"),
            "{message}"
        );
    }
}

#[test]
fn nan_payloads_compare_equal() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.parquet");
    let nan = Float64Array::from(vec![f64::NAN, 1.0]);
    let batch = RecordBatch::try_new(
        Arc::new(Schema::new(vec![Field::new("x", DataType::Float64, true)])),
        vec![Arc::new(nan)],
    )
    .unwrap();
    write(&input, OutputFormat::Parquet, &batch);
    BEFORE_COMPARE.with(|hook| {
        *hook.borrow_mut() = Some(Box::new(|staged| {
            let other_nan = f64::from_bits(0x7FF8_0000_0000_1234);
            let batch = RecordBatch::try_new(
                Arc::new(Schema::new(vec![Field::new("x", DataType::Float64, true)])),
                vec![Arc::new(Float64Array::from(vec![other_nan, 1.0]))],
            )
            .unwrap();
            write(staged, OutputFormat::Arrow, &batch);
        }));
    });
    let options = ConvertOptions {
        to: OutputFormat::Arrow,
        verify_values: true,
        ..Default::default()
    };
    let result = convert(&input, &dir.path().join("out.arrow"), &options, |_| {});
    BEFORE_COMPARE.with(|hook| *hook.borrow_mut() = None);
    result.unwrap();
}
