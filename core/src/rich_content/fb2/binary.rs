use std::collections::BTreeMap;

use quick_xml::events::Event;
use quick_xml::reader::Reader;

use crate::document_security::{SafetyError, WorkControl};

use super::super::docx_write::{jpeg_dimensions, png_dimensions};
use super::xml::{attribute, local_name, xml_error};

pub(super) const MAX_BINARIES: usize = 4_096;

pub(super) struct Picture {
    pub(super) media_type: &'static str,
    pub(super) width: u64,
    pub(super) height: u64,
    pub(super) bytes: Vec<u8>,
}

pub(super) enum Binary {
    Picture(Picture),
    Unsupported,
}

pub(super) struct Binaries {
    pub(super) by_id: BTreeMap<String, Binary>,
    pub(super) over_limit: u64,
}

pub(super) fn collect(text: &[u8], control: &WorkControl) -> Result<Binaries, SafetyError> {
    let mut reader = Reader::from_reader(text);
    let mut buffer = Vec::new();
    let mut binaries = Binaries {
        by_id: BTreeMap::new(),
        over_limit: 0,
    };
    let mut current: Option<(String, String)> = None;
    loop {
        control.checkpoint()?;
        match reader.read_event_into(&mut buffer).map_err(xml_error)? {
            Event::Start(element) if local_name(&element) == "binary" => {
                let id = attribute(&element, "id")?.unwrap_or_default();
                current = Some((id, String::new()));
            }
            Event::Text(content) => {
                if let Some((_, data)) = current.as_mut() {
                    data.extend(content.chars().filter(|c| !c.is_ascii_whitespace()));
                }
            }
            Event::End(element) if element.local_name().as_ref() == "binary" => {
                if let Some((id, data)) = current.take() {
                    if binaries.by_id.len() >= MAX_BINARIES {
                        binaries.over_limit += 1;
                    } else if !id.is_empty() {
                        binaries.by_id.entry(id).or_insert_with(|| decode(&data));
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    Ok(binaries)
}

fn decode(data: &str) -> Binary {
    let Some(bytes) = crate::binary::decode(data) else {
        return Binary::Unsupported;
    };
    let detected = png_dimensions(&bytes)
        .map(|(width, height)| ("image/png", u64::from(width), u64::from(height)))
        .or_else(|| {
            jpeg_dimensions(&bytes)
                .map(|(width, height)| ("image/jpeg", u64::from(width), u64::from(height)))
        });
    match detected {
        Some((media_type, width, height)) => Binary::Picture(Picture {
            media_type,
            width,
            height,
            bytes,
        }),
        None => Binary::Unsupported,
    }
}
