use super::*;

#[test]
fn a_clone_cancels_the_conversion_its_original_started() {
    let caller = ConversionCancellation::new();
    let worker = caller.clone();
    assert!(worker.checkpoint(Path::new("/tmp/a.csv"), DECODE).is_ok());

    caller.cancel();

    assert!(worker.is_cancelled());
    let error = worker
        .checkpoint(Path::new("/tmp/a.csv"), DECODE)
        .expect_err("a cancelled conversion stops");
    assert_eq!(error.kind(), "cancelled");
    assert_eq!(
        error.fields(),
        vec![
            ("path", "/tmp/a.csv".to_string()),
            ("stage", DECODE.to_string()),
        ]
    );
}
