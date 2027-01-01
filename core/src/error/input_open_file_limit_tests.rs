use super::*;

const CODES: &[i32] = if cfg!(windows) { &[4] } else { &[23, 24] };

const ADVICE: &str =
    "The open-file limit is too low: raise it with `ulimit -n` or run fewer conversions at once (--jobs on the command line), then try again.";

fn field<'a>(fields: &'a [(&'static str, String)], name: &str) -> Option<&'a str> {
    fields
        .iter()
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value.as_str())
}

#[test]
fn an_io_read_failure_out_of_descriptors_carries_the_advice() {
    for code in CODES {
        let source = std::io::Error::from_raw_os_error(*code);
        let os_text = source.to_string();
        let error = IqlebError::io(std::path::Path::new("a.csv"), source);
        assert_eq!(error.kind(), "io");
        assert_eq!(
            error.to_string(),
            format!("Could not read 'a.csv': {os_text}. {ADVICE}")
        );
        let fields = error.fields();
        assert_eq!(field(&fields, "path"), Some("a.csv"));
        assert_eq!(field(&fields, "detailTag"), Some("input-open-file-limit"));
        assert_eq!(
            field(&fields, "detail"),
            Some(format!("{os_text}. {ADVICE}").as_str())
        );
        assert_eq!(field(&fields, "innerMessage"), Some(os_text.as_str()));
    }
}

#[test]
fn a_read_failure_out_of_descriptors_carries_the_advice() {
    for code in CODES {
        let os_text = std::io::Error::from_raw_os_error(*code).to_string();
        let error = IqlebError::read(std::path::Path::new("a.sqlite"), &os_text);
        assert_eq!(error.kind(), "read-failed");
        let fields = error.fields();
        assert_eq!(field(&fields, "path"), Some("a.sqlite"));
        assert_eq!(field(&fields, "detailTag"), Some("input-open-file-limit"));
        assert_eq!(
            field(&fields, "detail"),
            Some(format!("{os_text}. {ADVICE}").as_str())
        );
        assert_eq!(field(&fields, "innerMessage"), Some(os_text.as_str()));
    }
}

#[test]
fn other_input_failures_keep_their_text_and_foreign_tag() {
    let source = std::io::Error::from_raw_os_error(2);
    let os_text = source.to_string();
    let error = IqlebError::io(std::path::Path::new("a.csv"), source);
    assert_eq!(
        error.to_string(),
        format!("Could not read 'a.csv': {os_text}")
    );
    let fields = error.fields();
    assert_eq!(field(&fields, "detailTag"), Some("foreign"));
    assert_eq!(field(&fields, "detail"), Some(os_text.as_str()));
    assert_eq!(field(&fields, "innerMessage"), None);
    let read = IqlebError::read(std::path::Path::new("a.csv"), "bad page");
    assert_eq!(field(&read.fields(), "detailTag"), Some("foreign"));
}

#[test]
fn the_output_side_keeps_its_own_tag() {
    for code in CODES {
        let os_text = std::io::Error::from_raw_os_error(*code).to_string();
        let error = IqlebError::write_foreign(std::path::Path::new("o.csv"), &os_text);
        let fields = error.fields();
        assert_eq!(field(&fields, "detailTag"), Some("output-open-file-limit"));
        assert_eq!(
            field(&fields, "detail"),
            Some(format!("{os_text}. {ADVICE}").as_str())
        );
    }
}

#[test]
fn a_wrapped_library_message_naming_the_open_file_limit_carries_the_advice() {
    for code in CODES {
        let os_text = std::io::Error::from_raw_os_error(*code).to_string();
        let wrapped = format!("External error: Failed to read, source: {os_text}");
        let error = IqlebError::read(std::path::Path::new("a.orc"), &wrapped);
        assert_eq!(error.kind(), "read-failed");
        assert_eq!(
            error.to_string(),
            format!("Failed while reading 'a.orc': {wrapped}. {ADVICE}")
        );
        let fields = error.fields();
        assert_eq!(field(&fields, "detailTag"), Some("input-open-file-limit"));
        assert_eq!(field(&fields, "innerMessage"), Some(wrapped.as_str()));
    }
}

#[test]
fn the_output_side_still_needs_the_whole_message_to_be_the_os_text() {
    let os_text = std::io::Error::from_raw_os_error(CODES[0]).to_string();
    let wrapped = format!("while renaming: {os_text}");
    let error = IqlebError::write_foreign(std::path::Path::new("o.csv"), &wrapped);
    assert_eq!(field(&error.fields(), "detailTag"), Some("foreign"));
}

#[test]
fn text_that_merely_echoes_the_os_error_is_not_an_open_file_limit() {
    let os_text = std::io::Error::from_raw_os_error(CODES[0]).to_string();
    for echoed in [
        format!("column '{os_text}' appears twice"),
        format!("{os_text} is not a valid value"),
        format!("table '{os_text}'"),
    ] {
        let error = IqlebError::read(std::path::Path::new("a.csv"), &echoed);
        let fields = error.fields();
        assert_eq!(field(&fields, "detailTag"), Some("foreign"), "{echoed}");
        assert!(!error.to_string().contains("ulimit"), "{echoed}");
    }
}

#[test]
fn a_temp_folder_failure_out_of_descriptors_gets_the_open_file_limit_advice() {
    for code in CODES {
        let os_text = std::io::Error::from_raw_os_error(*code).to_string();
        let error = IqlebError::temp_unusable("the workbook's integer cell table", &os_text);
        assert_eq!(error.kind(), "write-failed");
        let text = error.to_string();
        assert!(text.contains(&format!(
            "couldn't write the workbook's integer cell table in the temporary directory {}: {os_text}. {ADVICE}",
            std::env::temp_dir().display()
        )));
        assert!(!text.contains("TMPDIR"));
        assert_eq!(
            field(&error.fields(), "detailTag"),
            Some("output-open-file-limit")
        );
    }
}

#[test]
fn a_temp_folder_failure_for_another_cause_keeps_the_temp_folder_remedy() {
    let error = IqlebError::temp_unusable("the workbook's text table", "No space left on device");
    assert!(error.to_string().contains("point TMPDIR"));
    assert_eq!(field(&error.fields(), "detailTag"), Some("output-refused"));
}

#[test]
fn an_ours_read_failure_out_of_descriptors_carries_the_open_file_limit_advice() {
    for code in CODES {
        let os_text = std::io::Error::from_raw_os_error(*code).to_string();
        let error = IqlebError::read_ours(
            std::path::Path::new("a.mp3"),
            os_text.clone(),
            crate::Detail::media_refused,
        );
        assert_eq!(error.kind(), "read-failed");
        assert_eq!(
            field(&error.fields(), "detailTag"),
            Some("input-open-file-limit")
        );
        assert!(error.to_string().contains(ADVICE));
    }
    let refused = IqlebError::read_ours(
        std::path::Path::new("a.mp3"),
        "bad frame".to_owned(),
        crate::Detail::media_refused,
    );
    assert!(!refused.to_string().contains("ulimit"));
}

#[test]
fn an_ours_write_failure_out_of_descriptors_carries_the_open_file_limit_advice() {
    for code in CODES {
        let os_text = std::io::Error::from_raw_os_error(*code).to_string();
        let error = IqlebError::write_ours_message(
            std::path::Path::new("o.wav"),
            os_text.clone(),
            crate::Detail::media_refused,
        );
        assert_eq!(error.kind(), "write-failed");
        assert_eq!(
            field(&error.fields(), "detailTag"),
            Some("output-open-file-limit")
        );
        assert!(error.to_string().contains(ADVICE));
    }
    let refused = IqlebError::write_ours_message(
        std::path::Path::new("o.wav"),
        "bad frame".to_owned(),
        crate::Detail::media_refused,
    );
    assert!(!refused.to_string().contains("ulimit"));
}
