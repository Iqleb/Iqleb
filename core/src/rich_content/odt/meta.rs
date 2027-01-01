use quick_xml::events::Event;
use quick_xml::reader::NsReader;

use crate::document_security::{SafetyError, WorkControl};

use super::super::Metadata;
use super::body::reference_text;
use super::xml::{key, xml_error};

pub(super) fn read(xml: &[u8], control: &WorkControl) -> Result<Metadata, SafetyError> {
    let mut reader = NsReader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut metadata = Metadata::default();
    let mut field: Option<String> = None;
    let mut text = String::new();
    let mut last_modifier = None;
    loop {
        control.checkpoint()?;
        let (namespace, event) = reader
            .read_resolved_event_into(&mut buffer)
            .map_err(xml_error)?;
        match event {
            Event::Start(element) => {
                let name = key(&namespace, element.local_name());
                if matches!(
                    name.as_str(),
                    "dc:title"
                        | "dc:subject"
                        | "dc:description"
                        | "dc:language"
                        | "dc:creator"
                        | "meta:keyword"
                        | "meta:initial-creator"
                ) {
                    field = Some(name);
                    text.clear();
                }
            }
            Event::Text(content) => {
                if field.is_some() && text.len() < 64 * 1024 {
                    text.push_str(&content);
                }
            }
            Event::GeneralRef(reference) => {
                if let (Some(_), Some(value)) = (&field, reference_text(&reference)) {
                    if text.len() < 64 * 1024 {
                        text.push_str(&value);
                    }
                }
            }
            Event::End(_) => {
                if let Some(name) = field.take() {
                    let value = text.trim().to_owned();
                    if !value.is_empty() {
                        match name.as_str() {
                            "dc:title" => metadata.title = Some(value),
                            "dc:subject" => metadata.subject = Some(value),
                            "dc:description" => metadata.description = Some(value),
                            "dc:language" => metadata.language = Some(value),
                            "meta:keyword" => metadata.keywords.push(value),
                            "meta:initial-creator" => metadata.authors.push(value),
                            _ => last_modifier = Some(value),
                        }
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    if metadata.authors.is_empty() {
        metadata.authors.extend(last_modifier);
    }
    Ok(metadata)
}
