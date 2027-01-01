use super::*;

fn refused_read(code: &'static str) -> DocxReadError {
    DocxReadError::Refused {
        path: "/tmp/iqleb-document-Ab12Cd/document.docx".into(),
        code,
        stage: "document-control",
        message: format!("{code} at document-control: detail"),
    }
}

#[test]
fn reopen_keeps_cancel_deadline_and_limit_codes() {
    for code in ["cancelled", "timed-out", "limit-exceeded"] {
        match reopen_error(refused_read(code)) {
            DocxWriteError::Refused { code: actual, .. } => assert_eq!(actual, code),
            other => panic!("unexpected {other:?}"),
        }
    }
}

#[test]
fn reopen_failures_never_expose_the_staging_path() {
    for code in ["cancelled", "malformed", "limit-exceeded"] {
        let message = reopen_error(refused_read(code)).to_string();
        assert!(!message.contains("iqleb-document-"), "{message}");
    }
}

#[test]
fn reopen_keeps_validation_for_real_reopen_failures() {
    match reopen_error(refused_read("malformed")) {
        DocxWriteError::Refused { code, stage, .. } => {
            assert_eq!((code, stage), ("validation", "reopen"));
        }
        other => panic!("unexpected {other:?}"),
    }
}
