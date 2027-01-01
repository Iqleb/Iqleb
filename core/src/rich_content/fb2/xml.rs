use quick_xml::escape::unescape;
use quick_xml::events::BytesStart;

use crate::document_security::{SafetyCode, SafetyError};

use super::PART;

pub(super) fn xml_error(error: impl std::fmt::Display) -> SafetyError {
    SafetyError::target(SafetyCode::Malformed, "fb2-xml", PART, error.to_string())
}

pub(super) fn local_name(element: &BytesStart<'_>) -> String {
    let qualified = element.name();
    let name: &str = qualified.as_ref();
    name.rsplit(':').next().unwrap_or(name).to_owned()
}

pub(super) fn attribute(
    element: &BytesStart<'_>,
    wanted: &str,
) -> Result<Option<String>, SafetyError> {
    for attribute in element.attributes() {
        let attribute = attribute.map_err(xml_error)?;
        let key: &str = attribute.key.as_ref();
        if key.rsplit(':').next() == Some(wanted) {
            let raw = attribute.value.into_owned();
            let value = unescape(&raw)
                .map(|value| value.into_owned())
                .unwrap_or(raw);
            return Ok(Some(value));
        }
    }
    Ok(None)
}
