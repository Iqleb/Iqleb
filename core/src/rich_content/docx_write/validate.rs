use super::*;
use crate::rich_content::is_xml_character;

pub(super) fn validate_header_footer(header_footer: &HeaderFooter) -> Result<(), DocxWriteError> {
    if header_footer.paragraphs.is_empty() {
        return Err(unsupported(
            "empty header or footer",
            "the DOCX writer requires each referenced header/footer to contain at least one paragraph",
        ));
    }
    for paragraph in &header_footer.paragraphs {
        if paragraph.runs.iter().any(|run| run.link.is_some()) {
            return Err(unsupported(
                "header/footer hyperlinks",
                "hyperlinks in headers and footers are outside the initial DOCX writer subset",
            ));
        }
    }
    Ok(())
}

pub(super) fn validate_media(
    id: &MediaId,
    media: &EmbeddedMedia,
) -> Result<&'static str, DocxWriteError> {
    if media.bytes.len() > MAX_MEDIA_BYTES {
        return Err(unsupported(
            "embedded media size",
            format!(
                "media '{}' exceeds the {MAX_MEDIA_BYTES}-byte DOCX writer limit",
                id.0
            ),
        ));
    }
    match media.media_type.as_str() {
        "image/png" if png_dimensions(&media.bytes).is_some() => Ok("png"),
        "image/jpeg" if jpeg_dimensions(&media.bytes).is_some() => Ok("jpg"),
        "image/png" | "image/jpeg" => Err(unsupported(
            "embedded media",
            format!("media '{}' has a MIME type that does not match a bounded valid image header", id.0),
        )),
        other => Err(unsupported(
            "embedded media format",
            format!("media '{}' uses '{other}'; DOCX output currently supports only image/png and image/jpeg", id.0),
        )),
    }
}

pub(in crate::rich_content) fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    if bytes.len() < 24 || !bytes.starts_with(PNG_SIGNATURE) || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let height = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    (width > 0 && height > 0).then_some((width, height))
}

pub(in crate::rich_content) fn jpeg_dimensions(bytes: &[u8]) -> Option<(u16, u16)> {
    if bytes.len() < 4 || bytes[0..2] != [0xff, 0xd8] {
        return None;
    }
    let mut offset = 2usize;
    while offset + 4 <= bytes.len() {
        while offset < bytes.len() && bytes[offset] == 0xff {
            offset += 1;
        }
        let marker = *bytes.get(offset)?;
        offset += 1;
        if marker == 0xd9 || marker == 0xda {
            break;
        }
        if marker == 0x01 || (0xd0..=0xd7).contains(&marker) {
            continue;
        }
        let length = u16::from_be_bytes([*bytes.get(offset)?, *bytes.get(offset + 1)?]) as usize;
        if length < 7 || offset.checked_add(length)? > bytes.len() {
            return None;
        }
        if matches!(marker, 0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf) {
            let height = u16::from_be_bytes([bytes[offset + 3], bytes[offset + 4]]);
            let width = u16::from_be_bytes([bytes[offset + 5], bytes[offset + 6]]);
            return (width > 0 && height > 0).then_some((width, height));
        }
        offset += length;
    }
    None
}

pub(super) fn validate_document_strings(document: &Document) -> Result<(), DocxWriteError> {
    for value in [
        document.metadata.title.as_deref(),
        document.metadata.subject.as_deref(),
        document.metadata.language.as_deref(),
        document.metadata.description.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        validate_xml_string(value)?;
    }
    for author in &document.metadata.authors {
        validate_xml_string(author)?;
    }
    for keyword in &document.metadata.keywords {
        validate_xml_string(keyword)?;
    }
    for section in &document.sections {
        validate_section_strings(section)?;
    }
    for header_footer in document.header_footers.values() {
        for paragraph in &header_footer.paragraphs {
            validate_paragraph_strings(paragraph)?;
        }
    }
    Ok(())
}

fn validate_section_strings(section: &DocumentSection) -> Result<(), DocxWriteError> {
    for block in &section.blocks {
        match block {
            DocumentBlock::Paragraph(paragraph) => validate_paragraph_strings(paragraph)?,
            DocumentBlock::Table(table) => {
                validate_table(table)?;
                for row in &table.rows {
                    for cell in &row.cells {
                        for paragraph in &cell.paragraphs {
                            validate_paragraph_strings(paragraph)?;
                        }
                    }
                }
            }
            DocumentBlock::Image(image) => {
                if let Some(alt) = &image.alt_text {
                    validate_xml_string(alt)?;
                }
                if let Some(description) = &image.description {
                    validate_xml_string(description)?;
                }
            }
            DocumentBlock::PageBreak => {}
        }
    }
    Ok(())
}

fn validate_table(table: &SimpleTable) -> Result<(), DocxWriteError> {
    let Some(first_row) = table.rows.first() else {
        return Err(unsupported(
            "empty table",
            "the DOCX writer only emits non-empty rectangular simple tables",
        ));
    };
    if first_row.cells.is_empty() || table.rows.iter().any(|row| row.cells.is_empty()) {
        return Err(unsupported(
            "empty table row",
            "the DOCX writer only emits tables with at least one cell per row",
        ));
    }
    Ok(())
}

fn validate_paragraph_strings(paragraph: &Paragraph) -> Result<(), DocxWriteError> {
    if let Some(name) = &paragraph.style.name {
        validate_xml_string(name)?;
    }
    for run in &paragraph.runs {
        validate_xml_string(&run.text)?;
        if let Some(name) = &run.style.name {
            validate_xml_string(name)?;
        }
        if let Some(font) = &run.style.font_family {
            validate_xml_string(font)?;
        }
        if let Some(link) = &run.link {
            validate_xml_string(&link.target)?;
            if let Some(title) = &link.title {
                validate_xml_string(title)?;
            }
        }
    }
    Ok(())
}

fn validate_xml_string(value: &str) -> Result<(), DocxWriteError> {
    if value.contains('\r') {
        return Err(unsupported(
            "carriage-return text",
            "use LF line breaks in canonical document text; DOCX output does not normalize carriage returns",
        ));
    }
    if !value.chars().all(is_xml_character) {
        return Err(unsupported(
            "XML-invalid character",
            "the canonical document contains a character XML 1.0 cannot represent safely",
        ));
    }
    Ok(())
}

pub(super) fn validate_link(link: &Link) -> Result<(), DocxWriteError> {
    let target = link.target.as_str();
    if target.len() > 2_048 {
        return Err(unsupported(
            "hyperlink target",
            "DOCX hyperlink targets are limited to 2,048 bytes before output staging",
        ));
    }
    if is_same_document_fragment(target) {
        return Ok(());
    }
    let valid_http = ["https://", "http://"].iter().any(|prefix| {
        strip_link_scheme(target, prefix).is_some_and(|rest| {
            let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
            !authority.is_empty()
                && !authority.contains('@')
                && !authority.chars().any(char::is_whitespace)
        })
    });
    let valid_mailto = strip_link_scheme(target, "mailto:").is_some_and(|address| {
        address.matches('@').count() == 1
            && !address.starts_with('@')
            && !address.ends_with('@')
            && !address.contains('?')
            && !address.chars().any(char::is_whitespace)
    });
    if valid_http || valid_mailto {
        Ok(())
    } else {
        Err(unsupported(
            "hyperlink target",
            "DOCX output permits only inert http, https, simple mailto, and same-document #fragment hyperlinks",
        ))
    }
}
