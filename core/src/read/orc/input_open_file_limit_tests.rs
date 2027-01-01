use super::*;

#[test]
fn a_stripe_read_out_of_descriptors_carries_the_advice() {
    let source = std::io::Error::from_raw_os_error(if cfg!(windows) { 4 } else { 24 });
    let os_text = source.to_string();
    let error = read_error(
        Path::new("a.orc"),
        ArrowError::ExternalError(Box::new(source)),
    );
    assert_eq!(error.kind(), "read-failed");
    assert!(error.to_string().contains(&os_text));
    assert!(error.to_string().contains("`ulimit -n`"));
}
