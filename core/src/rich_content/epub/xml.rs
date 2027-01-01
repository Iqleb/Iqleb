use std::collections::BTreeMap;

use quick_xml::events::{BytesRef, BytesStart};

use crate::document_security::{
    reference_text as xml_reference_text, xhtml_entity, SafetyCode, SafetyError,
};

pub(super) fn xml_error(error: impl std::fmt::Display) -> SafetyError {
    SafetyError::new(SafetyCode::Malformed, "epub-xml", error.to_string())
}

pub(super) fn local_name(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

pub(super) fn attributes(
    element: &BytesStart<'_>,
) -> Result<BTreeMap<String, String>, SafetyError> {
    let mut output = BTreeMap::new();
    for attribute in element.attributes() {
        let attribute = attribute.map_err(xml_error)?;
        let key: &str = attribute.key.as_ref();
        output.insert(key.to_owned(), decode_references(&attribute.value));
    }
    Ok(output)
}

pub(super) fn attribute<'a>(values: &'a BTreeMap<String, String>, name: &str) -> Option<&'a str> {
    values
        .iter()
        .find(|(key, _)| local_name(key) == name)
        .map(|(_, value)| value.as_str())
}

pub(super) fn decode_references(raw: &str) -> String {
    let flattened: String = raw
        .chars()
        .map(|character| match character {
            '\t' | '\r' | '\n' => ' ',
            other => other,
        })
        .collect();
    let mut output = String::new();
    let mut rest = flattened.as_str();
    while let Some(index) = rest.find('&') {
        output.push_str(&rest[..index]);
        rest = &rest[index + 1..];
        let end = rest.bytes().take(33).position(|byte| byte == b';');
        let decoded = end.and_then(|end| reference_value(&rest[..end]).map(|text| (text, end)));
        match decoded {
            Some((text, end)) => {
                output.push_str(&text);
                rest = &rest[end + 1..];
            }
            None => output.push('&'),
        }
    }
    output.push_str(rest);
    output
}

fn reference_value(name: &str) -> Option<String> {
    xml_reference_text(name).or_else(|| xhtml_entity(name))
}

pub(super) fn reference_text(reference: &BytesRef<'_>) -> Option<String> {
    let name: &str = reference.as_ref();
    reference_value(name)
}
