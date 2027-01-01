use windows::core::Error;
use windows::Win32::Foundation::{ERROR_CANCELLED, ERROR_FILE_NOT_FOUND, E_FAIL};

use super::*;

#[test]
fn a_shown_dialog_is_ok() {
    assert!(settle(Path::new("orders.csv"), Ok(())).is_ok());
}

#[test]
fn a_cancelled_dialog_is_ok() {
    let cancelled = Err(Error::from(ERROR_CANCELLED));

    assert!(settle(Path::new("orders.csv"), cancelled).is_ok());
}

#[test]
fn any_other_failure_names_the_file_that_could_not_be_opened() {
    for failure in [Error::from(ERROR_FILE_NOT_FOUND), Error::from(E_FAIL)] {
        let error = settle(Path::new("C:\\data\\orders.csv"), Err(failure)).unwrap_err();

        assert_eq!(error.kind, "open-failed");
        assert_eq!(error.fields["path"], "C:\\data\\orders.csv");
        assert!(!error.fields["detail"].is_empty());
    }
}

#[test]
fn the_file_name_reaches_the_dialog_as_nul_terminated_utf16() {
    let name = nul_terminated(Path::new("C:\\data\\طلبات.csv"));

    assert_eq!(name.last(), Some(&0));
    assert_eq!(name.iter().filter(|unit| **unit == 0).count(), 1);
    assert_eq!(
        String::from_utf16(&name[..name.len() - 1]).unwrap(),
        "C:\\data\\طلبات.csv"
    );
}
