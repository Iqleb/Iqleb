use std::collections::BTreeMap;

use quick_xml::events::BytesStart;
use quick_xml::name::{LocalName, ResolveResult};
use quick_xml::reader::NsReader;

use crate::document_security::{SafetyCode, SafetyError};

pub(super) type Attributes = BTreeMap<String, String>;

pub(super) const NAMESPACES: [(&str, &str); 14] = [
    ("urn:oasis:names:tc:opendocument:xmlns:office:1.0", "office"),
    ("urn:oasis:names:tc:opendocument:xmlns:text:1.0", "text"),
    ("urn:oasis:names:tc:opendocument:xmlns:table:1.0", "table"),
    ("urn:oasis:names:tc:opendocument:xmlns:drawing:1.0", "draw"),
    ("urn:oasis:names:tc:opendocument:xmlns:style:1.0", "style"),
    (
        "urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0",
        "fo",
    ),
    (
        "urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0",
        "svg",
    ),
    ("urn:oasis:names:tc:opendocument:xmlns:meta:1.0", "meta"),
    (
        "urn:oasis:names:tc:opendocument:xmlns:manifest:1.0",
        "manifest",
    ),
    ("urn:oasis:names:tc:opendocument:xmlns:script:1.0", "script"),
    ("http://www.w3.org/1999/xlink", "xlink"),
    ("http://purl.org/dc/elements/1.1/", "dc"),
    ("http://www.w3.org/1998/Math/MathML", "math"),
    (
        "urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0",
        "number",
    ),
];

pub(super) fn xml_error(error: impl std::fmt::Display) -> SafetyError {
    SafetyError::new(SafetyCode::Malformed, "odt-xml", error.to_string())
}

fn prefix(namespace: &ResolveResult<'_>) -> &'static str {
    match namespace {
        ResolveResult::Bound(bound) => NAMESPACES
            .iter()
            .find(|(uri, _)| bound.as_ref() == *uri)
            .map_or("other", |(_, prefix)| prefix),
        _ => "none",
    }
}

pub(super) fn key(namespace: &ResolveResult<'_>, local: LocalName<'_>) -> String {
    format!("{}:{}", prefix(namespace), local.as_ref())
}

pub(super) fn attributes(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
) -> Result<Attributes, SafetyError> {
    let mut output = BTreeMap::new();
    for attribute in element.attributes() {
        let attribute = attribute.map_err(xml_error)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        let value = attribute
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .map_err(xml_error)?
            .into_owned();
        output.insert(key(&namespace, local), value);
    }
    Ok(output)
}

pub(super) fn length_emu(value: &str) -> Option<i64> {
    let value = value.trim();
    let split = value.find(|character: char| character.is_ascii_alphabetic())?;
    let (number, unit) = value.split_at(split);
    let number: f64 = number.trim().parse().ok()?;
    let per_unit = match unit {
        "cm" => 360_000.0,
        "mm" => 36_000.0,
        "in" => 914_400.0,
        "pt" => 12_700.0,
        "pc" => 152_400.0,
        "px" => 9_525.0,
        _ => return None,
    };
    let emu = (number * per_unit).round();
    (emu.is_finite() && (1.0..=1.0e12).contains(&emu)).then_some(emu as i64)
}
