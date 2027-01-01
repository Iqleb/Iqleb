mod budget;
mod checks;
mod input;
mod relationships;
#[cfg(test)]
mod relationships_tests;
#[cfg(test)]
mod tests;
mod xhtml_entities;

use std::collections::HashSet;
use std::io::{self, BufRead, BufReader, Read};

use quick_xml::events::Event;
use quick_xml::reader::Reader;

use crate::document_security::error::charge;
use crate::document_security::xml_encoding::XmlDecoder;
use crate::document_security::{SafetyCode, SafetyError, WorkControl, XmlLimits};
pub(crate) use budget::{Relationship, XmlReport};
pub(super) use budget::{RelationshipPolicy, XmlBudget};
use checks::{
    check_attributes, check_event_size, check_next_relationship_count, local_name, record_part_text,
};
use input::{map_xml_error, XmlInput};
pub(crate) use relationships::is_inert_hyperlink_target;
use relationships::{is_custom_xml_part, validate_relationship};
pub(super) use relationships::{
    reachable_parts, validate_embedded_workbooks, validate_relationship_chains,
};
pub(crate) use xhtml_entities::{reference_text, xhtml_entity};

const READ_CHECKPOINT_BYTES: usize = 64 * 1024;

pub(crate) fn depth_error(part: &str, depth: usize, limit: usize) -> SafetyError {
    SafetyError::limit("xml", "XML element depth", depth as u64, limit as u64).with_detail(format!(
        "{part}: XML element depth is {depth}, above the {limit} limit"
    ))
}

pub(super) fn validate_xml<R: BufRead>(
    part: &str,
    input: R,
    limits: &XmlLimits,
    control: &WorkControl,
    budget: &mut XmlBudget,
) -> Result<XmlReport, SafetyError> {
    validate_xml_scoped(part, input, limits, control, budget, true, false)
}

fn has_internal_subset(declaration: &str) -> bool {
    declaration.contains('[')
}

fn is_decoder_error(error: &io::Error) -> bool {
    error
        .get_ref()
        .and_then(|source| source.downcast_ref::<SafetyError>())
        .is_some_and(|source| source.code() == SafetyCode::Malformed)
}

fn is_undecodable(error: &quick_xml::Error) -> bool {
    match error {
        quick_xml::Error::Encoding(_) => true,
        quick_xml::Error::Io(source) => is_decoder_error(source),
        _ => false,
    }
}

fn drain<R: Read>(reader: &mut R) -> io::Result<()> {
    let mut buffer = [0u8; READ_CHECKPOINT_BYTES];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => return Ok(()),
            Ok(_) => {}
            Err(error) if is_decoder_error(&error) => {}
            Err(error) => return Err(error),
        }
    }
}

fn rootless_error(part: &str) -> SafetyError {
    SafetyError::new(
        SafetyCode::Malformed,
        "xml",
        format!("{part}: XML document has no balanced root element"),
    )
}

pub(super) fn validate_xml_scoped<R: BufRead>(
    part: &str,
    input: R,
    limits: &XmlLimits,
    control: &WorkControl,
    budget: &mut XmlBudget,
    enforce_depth: bool,
    defer_rootless: bool,
) -> Result<XmlReport, SafetyError> {
    control.checkpoint()?;

    let permitted_input_bytes = limits.max_part_bytes.min(
        limits
            .max_package_xml_bytes
            .saturating_sub(budget.package_xml_bytes),
    );
    let counted = XmlInput::new(XmlDecoder::new(input, part), permitted_input_bytes, control);
    let mut reader = Reader::from_reader(BufReader::with_capacity(READ_CHECKPOINT_BYTES, counted));
    reader.config_mut().check_comments = true;
    reader.config_mut().check_end_names = true;

    let is_relationship_part = part.ends_with(".rels");
    let mut buffer = Vec::new();
    let mut depth = 0usize;
    let mut max_depth = 0usize;
    let mut events = 0u64;
    let mut part_text_bytes = 0u64;
    let mut relationships = Vec::new();
    let mut relationship_ids = HashSet::new();
    let mut saw_element = false;
    let mut undecodable = None;

    loop {
        control.checkpoint()?;
        let event = match reader.read_event_into(&mut buffer) {
            Ok(event) => event,
            Err(error) if defer_rootless && is_undecodable(&error) => {
                undecodable = Some(map_xml_error(error, part));
                break;
            }
            Err(error) => return Err(map_xml_error(error, part)),
        };

        if !matches!(event, Event::Eof) {
            charge(&mut events, 1, limits.max_events, "xml", "XML events")?;
        }

        let opens = matches!(event, Event::Start(_));
        match event {
            Event::Start(element) | Event::Empty(element) => {
                saw_element = true;
                check_event_size(element.len(), limits)?;
                check_attributes(&element, limits, part, budget.xhtml)?;
                if opens {
                    depth = depth.checked_add(1).ok_or_else(|| {
                        SafetyError::limit(
                            "xml",
                            "XML element depth",
                            u64::MAX,
                            limits.max_depth as u64,
                        )
                    })?;
                    max_depth = max_depth.max(depth);
                    if enforce_depth && depth > limits.max_depth {
                        return Err(depth_error(part, depth, limits.max_depth));
                    }
                }
                if is_relationship_part && local_name(element.name().as_ref()) == "Relationship" {
                    check_next_relationship_count(relationships.len(), limits)?;
                    relationships.extend(validate_relationship(
                        part,
                        &element,
                        limits,
                        budget,
                        &mut relationship_ids,
                    )?);
                }
            }
            Event::End(element) => {
                check_event_size(element.len(), limits)?;
                depth = depth.checked_sub(1).ok_or_else(|| {
                    SafetyError::new(
                        SafetyCode::Malformed,
                        "xml",
                        "end element without an opening element",
                    )
                })?;
            }
            Event::Text(text) => {
                let raw: &str = &text;
                check_event_size(raw.len(), limits)?;
                let bytes = u64::try_from(raw.len()).unwrap_or(u64::MAX);
                record_part_text(&mut part_text_bytes, bytes, limits)?;
                budget.record_text(bytes, limits)?;
            }
            Event::CData(text) => {
                let raw: &str = &text;
                check_event_size(raw.len(), limits)?;
                let bytes = u64::try_from(raw.len()).unwrap_or(u64::MAX);
                record_part_text(&mut part_text_bytes, bytes, limits)?;
                budget.record_text(bytes, limits)?;
            }
            Event::Comment(comment) => {
                check_event_size(comment.len(), limits)?;
            }
            Event::Decl(declaration) => {
                check_event_size(declaration.len(), limits)?;
            }
            Event::PI(instruction) if budget.xhtml || is_custom_xml_part(part) => {
                check_event_size(instruction.len(), limits)?;
            }
            Event::PI(_) => {
                return Err(SafetyError::new(
                    SafetyCode::UnsupportedFeature,
                    "xml",
                    format!("{part}: processing instructions are refused"),
                ));
            }
            Event::DocType(declaration) if budget.xhtml && !has_internal_subset(&declaration) => {
                check_event_size(declaration.len(), limits)?;
            }
            Event::DocType(_) => {
                return Err(SafetyError::new(
                    SafetyCode::UnsupportedFeature,
                    "xml",
                    format!("{part}: DTD and DOCTYPE declarations are refused"),
                ));
            }
            Event::GeneralRef(reference) => {
                let name: &str = &reference;
                check_event_size(name.len(), limits)?;
                let bytes = match name {
                    "amp" | "lt" | "gt" | "apos" | "quot" => 1,
                    _ if reference.is_char_ref() => reference
                        .resolve_char_ref()
                        .map_err(|_| {
                            SafetyError::new(
                                SafetyCode::Malformed,
                                "xml",
                                format!("{part}: a character reference is damaged"),
                            )
                        })?
                        .ok_or_else(|| {
                            SafetyError::new(
                                SafetyCode::Malformed,
                                "xml",
                                format!("{part}: missing character reference"),
                            )
                        })?
                        .len_utf8() as u64,
                    _ if budget.xhtml && xhtml_entity(name).is_some() => {
                        xhtml_entity(name).map_or(0, |decoded| decoded.len() as u64)
                    }
                    _ => {
                        return Err(SafetyError::new(
                            SafetyCode::UnsupportedFeature,
                            "xml",
                            format!("{part}: custom entities are refused"),
                        ));
                    }
                };
                record_part_text(&mut part_text_bytes, bytes, limits)?;
                budget.record_text(bytes, limits)?;
            }
            Event::Eof => break,
        }
        buffer.clear();
    }

    if undecodable.is_some() {
        drain(reader.get_mut())
            .map_err(|error| map_xml_error(quick_xml::Error::Io(error.into()), part))?;
    }
    let deferred = match undecodable {
        Some(error) => Some(error),
        None if depth != 0 || !saw_element => {
            if !defer_rootless {
                return Err(rootless_error(part));
            }
            Some(rootless_error(part))
        }
        None => None,
    };
    let bytes = reader.get_ref().get_ref().bytes_read();
    drop(reader);
    budget.record_xml_bytes(bytes, limits)?;
    Ok(XmlReport {
        part: part.to_owned(),
        bytes,
        text_bytes: part_text_bytes,
        max_depth,
        relationships,
        deferred,
    })
}
