use super::is_damaged_package;
use std::io::{Error, ErrorKind};
use zip::result::ZipError;

#[test]
fn a_package_the_zip_reader_rejects_is_damaged() {
    assert!(is_damaged_package(&ZipError::InvalidArchive(
        "Could not find EOCD".into()
    )));
    assert!(is_damaged_package(&ZipError::UnsupportedArchive(
        "unsupported"
    )));
    assert!(is_damaged_package(&ZipError::Io(Error::from(
        ErrorKind::UnexpectedEof
    ))));
}

#[test]
fn an_environment_fault_is_not_a_damaged_package() {
    for kind in [
        ErrorKind::NotFound,
        ErrorKind::PermissionDenied,
        ErrorKind::Other,
    ] {
        assert!(
            !is_damaged_package(&ZipError::Io(Error::from(kind))),
            "{kind:?}"
        );
    }
    assert!(!is_damaged_package(&ZipError::Io(
        Error::from_raw_os_error(24)
    )));
    assert!(!is_damaged_package(&ZipError::Io(
        Error::from_raw_os_error(23)
    )));
    assert!(!is_damaged_package(&ZipError::Io(
        Error::from_raw_os_error(5)
    )));
    assert!(!is_damaged_package(&ZipError::FileNotFound));
}
