use super::os_failure::in_house_io;
use super::*;
use crate::detail::Ours;
use std::io::ErrorKind;
use std::path::Path;

fn field<'a>(fields: &'a [(&'static str, String)], name: &str) -> Option<&'a str> {
    fields
        .iter()
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value.as_str())
}

fn tag(error: &IqlebError) -> String {
    field(&error.fields(), "detailTag").unwrap().to_owned()
}

#[test]
fn an_in_house_reservation_sentence_is_tagged_output_refused_with_its_text_unchanged() {
    for text in [
        "the run was interrupted",
        "could not reserve a unique temporary file",
    ] {
        let error =
            IqlebError::write_error(Path::new("out.csv"), in_house_io(ErrorKind::Other, text));
        assert_eq!(error.kind(), "write-failed");
        assert_eq!(
            error.to_string(),
            format!("Failed while writing 'out.csv': {text}")
        );
        assert_eq!(tag(&error), "output-refused");
    }
}

#[test]
fn an_operating_system_or_plain_io_error_through_the_same_funnel_stays_foreign() {
    for source in [
        std::io::Error::from_raw_os_error(28),
        std::io::Error::other("the run was interrupted"),
    ] {
        let error = IqlebError::write_error(Path::new("out.csv"), source);
        assert_eq!(tag(&error), "foreign");
    }
}

#[test]
fn an_in_house_sentence_inside_an_input_io_error_is_read_refused_and_an_os_error_is_foreign() {
    let own = IqlebError::io(
        Path::new("a.jpg"),
        in_house_io(ErrorKind::Other, "the vector picture has no form"),
    );
    assert_eq!(tag(&own), "read-refused");
    assert!(
        own.to_string().ends_with("the vector picture has no form"),
        "{own}"
    );
    let os = IqlebError::io(Path::new("a.jpg"), std::io::Error::from_raw_os_error(5));
    assert_eq!(tag(&os), "foreign");
}

#[test]
fn an_unusable_temporary_directory_is_output_refused_with_its_text_unchanged() {
    let error = IqlebError::temp_unusable(
        "the staged DOCX package",
        "No space left on device (os error 28)",
    );
    assert_eq!(tag(&error), "output-refused");
    assert!(
        error
            .to_string()
            .contains("Free space there, make it writable"),
        "{error}"
    );
}

fn refusal(code: &'static str, stage: &'static str, message: String) -> IqlebError {
    IqlebError::DocumentRefused {
        path: "out".into(),
        code,
        stage,
        message,
    }
}

#[test]
fn an_io_refusal_is_tagged_by_the_stage_that_wrote_its_sentence() {
    let replace = IqlebError::write_ours(
        Path::new("out.docx"),
        Ours::OutputReplaceRefused {
            message: "Operation not permitted (os error 1)".into(),
        },
    )
    .to_string();
    assert_eq!(
        tag(&refusal("io", "atomic-output", replace)),
        "output-replace-refused"
    );
    let os = IqlebError::write_foreign(Path::new("out.docx"), "Permission denied (os error 13)")
        .to_string();
    assert_eq!(tag(&refusal("io", "atomic-output", os)), "foreign");
    let package = "Could not assemble the EPUB package: an image has no media bytes".to_owned();
    assert_eq!(
        tag(&refusal("io", "epub-write", package.clone())),
        "document-refused"
    );
    assert_eq!(
        tag(&refusal("io", "odt-write", package.clone())),
        "document-refused"
    );
    assert_eq!(tag(&refusal("io", "reopen", package)), "foreign");
}

#[test]
fn a_document_replacement_refusal_carries_only_the_system_text_as_inner_message() {
    let system = "Operation not permitted (os error 1)";
    let message = IqlebError::write_ours(
        Path::new("out"),
        Ours::OutputReplaceRefused {
            message: system.into(),
        },
    )
    .to_string();
    let fields = refusal("io", "atomic-output", message.clone()).fields();
    assert!(
        fields.contains(&("innerMessage", system.to_owned())),
        "{fields:?}"
    );
    assert!(fields.contains(&("detail", message)), "{fields:?}");
}
