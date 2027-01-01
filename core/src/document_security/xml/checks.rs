use quick_xml::events::BytesStart;

use crate::document_security::error::charge;
use crate::document_security::{SafetyCode, SafetyError, XmlLimits};

pub(super) fn check_attributes(
    element: &BytesStart<'_>,
    limits: &XmlLimits,
    part: &str,
    xhtml: bool,
) -> Result<(), SafetyError> {
    let mut count = 0u64;
    for attribute in element.attributes() {
        charge(
            &mut count,
            1,
            limits.max_attributes_per_element as u64,
            "xml",
            "attributes per element",
        )?;
        let attribute = attribute.map_err(|_| {
            SafetyError::new(
                SafetyCode::Malformed,
                "xml",
                format!("{part}: an attribute is damaged"),
            )
        })?;
        if !xhtml {
            attribute
                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .map_err(|_| {
                    SafetyError::new(
                        SafetyCode::Malformed,
                        "xml",
                        format!("{part}: an attribute value is damaged"),
                    )
                })?;
        }
    }
    Ok(())
}

pub(super) fn check_event_size(bytes: usize, limits: &XmlLimits) -> Result<(), SafetyError> {
    let bytes = u64::try_from(bytes).unwrap_or(u64::MAX);
    if bytes > limits.max_text_event_bytes {
        return Err(SafetyError::limit(
            "xml",
            "XML event bytes",
            bytes,
            limits.max_text_event_bytes,
        ));
    }
    Ok(())
}

pub(super) fn check_next_relationship_count(
    current: usize,
    limits: &XmlLimits,
) -> Result<(), SafetyError> {
    let observed = u64::try_from(current).unwrap_or(u64::MAX).saturating_add(1);
    if observed > limits.max_relationships_per_part {
        return Err(SafetyError::limit(
            "relationships",
            "relationships in XML part",
            observed,
            limits.max_relationships_per_part,
        ));
    }
    Ok(())
}

pub(super) fn record_part_text(
    part_text_bytes: &mut u64,
    bytes: u64,
    limits: &XmlLimits,
) -> Result<(), SafetyError> {
    charge(
        part_text_bytes,
        bytes,
        limits.max_text_bytes,
        "xml",
        "decoded text bytes",
    )
}

pub(super) fn local_name(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}
