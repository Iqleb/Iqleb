use crate::detail::{Detail, Ours};

const OUT_OF_DESCRIPTORS: &[i32] = if cfg!(windows) { &[4] } else { &[23, 24] };

pub(crate) fn is_out_of_descriptors(error: &std::io::Error) -> bool {
    error
        .raw_os_error()
        .is_some_and(|code| OUT_OF_DESCRIPTORS.contains(&code))
}

pub(super) fn input_detail(error: &std::io::Error) -> Detail {
    if is_out_of_descriptors(error) {
        Detail::ours(Ours::InputOpenFileLimit {
            message: error.to_string(),
        })
    } else if let Some(message) = in_house_text(error) {
        Detail::ours(Ours::ReadRefused { message })
    } else {
        Detail::foreign(error)
    }
}

pub(crate) fn out_of_descriptors_cause(text: &str) -> Option<std::io::Error> {
    OUT_OF_DESCRIPTORS
        .iter()
        .find(|code| text.ends_with(&std::io::Error::from_raw_os_error(**code).to_string()))
        .map(|code| std::io::Error::from_raw_os_error(*code))
}

pub(crate) fn ends_with_out_of_descriptors(text: &str) -> bool {
    out_of_descriptors_cause(text).is_some()
}

pub(crate) fn system_failure(error: &(dyn std::error::Error + 'static)) -> Option<String> {
    let mut current = Some(error);
    while let Some(node) = current {
        if let Some(io) = node.downcast_ref::<std::io::Error>() {
            if let Some(code) = io.raw_os_error() {
                return Some(std::io::Error::from_raw_os_error(code).to_string());
            }
            if let Some(inner) = io.get_ref().and_then(|inner| system_failure(inner)) {
                return Some(inner);
            }
        }
        current = node.source();
    }
    None
}

pub(crate) fn cause_text(error: &std::io::Error) -> String {
    system_failure(error).unwrap_or_else(|| {
        let text = error.to_string();
        match text.rfind(" at path \"") {
            Some(end) => text[..end].to_owned(),
            None => text,
        }
    })
}

pub(super) fn is_out_of_descriptors_text(text: &str) -> bool {
    OUT_OF_DESCRIPTORS
        .iter()
        .any(|code| text == std::io::Error::from_raw_os_error(*code).to_string())
}

#[derive(Debug)]
struct InHouseText(String);

impl std::fmt::Display for InHouseText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for InHouseText {}

pub(crate) fn in_house_io(kind: std::io::ErrorKind, text: impl Into<String>) -> std::io::Error {
    std::io::Error::new(kind, InHouseText(text.into()))
}

pub(crate) fn in_house_text(error: &(dyn std::error::Error + 'static)) -> Option<String> {
    let mut current = Some(error);
    while let Some(node) = current {
        if let Some(io) = node.downcast_ref::<std::io::Error>() {
            if let Some(text) = io
                .get_ref()
                .and_then(|inner| inner.downcast_ref::<InHouseText>())
            {
                return Some(text.0.clone());
            }
        }
        current = node.source();
    }
    None
}
