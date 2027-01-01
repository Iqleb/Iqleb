use super::*;

#[test]
fn a_package_open_out_of_descriptors_is_not_a_workbook_refusal() {
    let source = std::io::Error::from_raw_os_error(if cfg!(windows) { 4 } else { 24 });
    let Err(error) = zip_kind_of(Path::new("a.ods"), Err(zip::result::ZipError::Io(source))) else {
        panic!("an open that ran out of descriptors must be refused");
    };
    assert_eq!(error.kind(), "io");
    assert!(error.to_string().starts_with("Could not read 'a.ods': "));
    assert!(error.to_string().contains("`ulimit -n`"));
}

#[test]
fn other_package_open_failures_still_yield_no_kind() {
    let source = std::io::Error::from_raw_os_error(2);
    assert!(matches!(
        zip_kind_of(Path::new("a.ods"), Err(zip::result::ZipError::Io(source))),
        Ok(None)
    ));
    assert!(matches!(
        zip_kind_of(
            Path::new("a.ods"),
            Err(zip::result::ZipError::InvalidArchive("x".into()))
        ),
        Ok(None)
    ));
}
