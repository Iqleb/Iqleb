use quick_xml::events::Event;
use quick_xml::reader::Reader;

use super::*;

const MAX_XMP_BYTES: usize = 1024 * 1024;
const MAX_XMP_EVENTS: u64 = 20_000;
const MAX_XMP_TEXT_BYTES: u64 = 64 * 1024;
const XMP_PART: &str = "pdf-xmp";

pub(super) fn xmp_title<'a>(
    catalog: &[u8],
    objects: &BTreeMap<ObjectId, RawObject<'a>>,
    budget: &mut PdfBudget<'_>,
    control: &WorkControl,
) -> Result<Option<String>, SafetyError> {
    let Some(object) = dictionary_entry(catalog, b"/Metadata", control)?
        .and_then(first_reference)
        .and_then(|id| objects.get(&id))
    else {
        return Ok(None);
    };
    if object.stream.is_none_or(|raw| raw.len() > MAX_XMP_BYTES) {
        return Ok(None);
    }
    let mut packet = Vec::new();
    let decoded = decode_stream(
        object,
        StreamOrigin {
            object: 0,
            page: None,
        },
        objects,
        &mut packet,
        budget,
        control,
    );
    match decoded {
        Ok(()) if packet.len() <= MAX_XMP_BYTES => parse_title(&packet, control),
        Err(error) if matches!(error.code(), SafetyCode::Cancelled | SafetyCode::TimedOut) => {
            Err(error)
        }
        _ => Ok(None),
    }
}

fn strip_wrapper(packet: &[u8]) -> &[u8] {
    const OPEN: &[u8] = b"<?xpacket";
    let mut packet = packet.trim_ascii();
    if packet.starts_with(OPEN) {
        if let Some(end) = packet.windows(2).position(|pair| pair == b"?>") {
            packet = packet[end + 2..].trim_ascii_start();
        }
    }
    if packet.ends_with(b"?>") {
        if let Some(start) = packet
            .windows(OPEN.len())
            .rposition(|window| window == OPEN)
        {
            packet = packet[..start].trim_ascii_end();
        }
    }
    packet
}

fn parse_title(packet: &[u8], control: &WorkControl) -> Result<Option<String>, SafetyError> {
    let limits = XmlLimits {
        max_part_bytes: MAX_XMP_BYTES as u64,
        max_text_bytes: MAX_XMP_TEXT_BYTES,
        max_events: MAX_XMP_EVENTS,
        ..XmlLimits::default()
    };
    let packet = strip_wrapper(packet);
    if !packet.starts_with(b"<") {
        return Ok(None);
    }
    match validate_xml_bytes(XMP_PART, packet, &limits, control) {
        Ok(_) => {}
        Err(error) if matches!(error.code(), SafetyCode::Cancelled | SafetyCode::TimedOut) => {
            return Err(error)
        }
        Err(_) => return Ok(None),
    }
    let mut reader = Reader::from_reader(packet);
    let mut buffer = Vec::new();
    let mut in_title = false;
    let mut title = String::new();
    loop {
        control.checkpoint()?;
        let Ok(event) = reader.read_event_into(&mut buffer) else {
            return Ok(None);
        };
        match event {
            Event::Start(element) if element.name().as_ref() == "dc:title" => in_title = true,
            Event::End(element) if in_title => {
                let name = element.name();
                if matches!(name.as_ref(), "dc:title" | "rdf:li") {
                    break;
                }
            }
            Event::Text(text) if in_title => title.push_str(&text),
            Event::CData(text) if in_title => title.push_str(&text),
            Event::GeneralRef(reference) if in_title => {
                let name: &str = reference.as_ref();
                match name {
                    "amp" => title.push('&'),
                    "lt" => title.push('<'),
                    "gt" => title.push('>'),
                    "apos" => title.push('\''),
                    "quot" => title.push('"'),
                    _ => match reference.resolve_char_ref() {
                        Ok(Some(character)) => title.push(character),
                        _ => return Ok(None),
                    },
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    Ok((!title.is_empty()).then_some(title))
}

#[cfg(test)]
mod tests;
