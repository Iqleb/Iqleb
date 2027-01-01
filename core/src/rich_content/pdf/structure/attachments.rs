use super::*;

pub(super) fn attachment_slot(
    key: &[u8],
    frames: &mut [DictionaryFrame],
    dict: &[u8],
    control: &WorkControl,
) -> Result<bool, SafetyError> {
    let depth = frames.len();
    if key == b"Names" {
        return Ok(true);
    }
    if key == b"AF" {
        return Ok(depth == 1);
    }
    match frames.last_mut() {
        Some(frame) if key == b"FS" && depth <= 2 => {
            if frame.file_attachment.is_none() {
                let subtype = dictionary_entry(&dict[frame.start..], b"/Subtype", control)?;
                frame.file_attachment = Some(subtype == Some(b"/FileAttachment"));
            }
            Ok(frame.file_attachment == Some(true))
        }
        _ => Ok(false),
    }
}

pub(super) fn embedded_attachment(dict: &[u8], control: &WorkControl) -> Result<bool, SafetyError> {
    let mut lexer = Lexer {
        bytes: dict,
        position: 0,
    };
    if lexer.syntax_token(control)? != Some(b"<<") {
        return Ok(false);
    }
    let (mut embedded, mut external) = (false, false);
    while let Some(key) = lexer.syntax_token(control)?.filter(|key| *key != b">>") {
        let Some(key) = key.strip_prefix(b"/").map(decoded_name).transpose()? else {
            return Ok(false);
        };
        lexer.skip_whitespace_and_comments(control)?;
        let start = lexer.position;
        lexer.skip_value(control, 0)?;
        match key.as_slice() {
            b"EF" => embedded = has_reference(&dict[start..lexer.position], control)?,
            b"Win" | b"Mac" | b"Unix" | b"DOS" | b"FS" => external = true,
            _ => {}
        }
    }
    Ok(embedded && !external)
}

pub(super) fn has_reference(value: &[u8], control: &WorkControl) -> Result<bool, SafetyError> {
    let mut lexer = Lexer {
        bytes: value,
        position: 0,
    };
    while let Some(token) = lexer.syntax_token(control)? {
        if token == b"R" {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(in crate::rich_content::pdf) fn warn_attachments(
    assembly: &mut PdfAssembly<'_, '_>,
    count: u64,
) -> Result<(), SafetyError> {
    if count == 0 {
        return Ok(());
    }
    let message = if count == 1 {
        "1 PDF embedded file attachment was not read and was omitted.".to_owned()
    } else {
        format!("{count} PDF embedded file attachments were not read and were omitted.")
    };
    warn(
        assembly,
        None,
        "embedded file attachment",
        DiagnosticAction::Omitted,
        FidelityImpact::PartialContent,
        &message,
        PdfReason::AttachmentOmitted.reason().with("count", count),
    )
}

pub(super) fn action_kind(name: &[u8]) -> Option<PdfActionKind> {
    match name {
        b"Launch" => Some(PdfActionKind::Launch),
        b"GoToR" => Some(PdfActionKind::GoToRemote),
        b"SubmitForm" => Some(PdfActionKind::SubmitForm),
        b"ImportData" => Some(PdfActionKind::ImportData),
        b"JavaScript" | b"JS" => Some(PdfActionKind::JavaScript),
        b"Filespec" => Some(PdfActionKind::ExternalFile),
        _ => None,
    }
}
