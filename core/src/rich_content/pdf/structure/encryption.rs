use super::*;

pub(in crate::rich_content::pdf) fn reject_trailer_encryption(
    bytes: &[u8],
    budget: &PdfBudget<'_>,
    control: &WorkControl,
) -> Result<(), SafetyError> {
    let marker = bytes
        .windows(b"Encrypt".len())
        .rposition(|window| window == b"Encrypt")
        .max(bytes.iter().rposition(|byte| *byte == b'#'));
    let mut from = 0usize;
    let mut scanned = 0usize;
    while let Some(relative) = find_subslice_checked(&bytes[from..], b"trailer", control)? {
        from += relative + b"trailer".len();
        if from < scanned {
            if marker.is_some_and(|last| last >= from) {
                return budget.encrypted();
            }
            continue;
        }
        let (found, end) = dictionary_key_span(&bytes[from..], b"Encrypt", control)?;
        if found {
            return budget.encrypted();
        }
        scanned = from + end;
    }
    Ok(())
}

pub(in crate::rich_content::pdf) fn reject_encrypted_xref_streams(
    objects: &BTreeMap<ObjectId, RawObject<'_>>,
    budget: &PdfBudget<'_>,
    control: &WorkControl,
) -> Result<(), SafetyError> {
    for object in objects.values() {
        if object.kind == Some(b"/XRef") && dictionary_has_key(object.dict, b"Encrypt", control)? {
            budget.encrypted()?;
        }
    }
    Ok(())
}

pub(in crate::rich_content::pdf) fn reject_encrypted_xref_streams_and_actions(
    objects: &BTreeMap<ObjectId, RawObject<'_>>,
    budget: &PdfBudget<'_>,
    control: &WorkControl,
) -> Result<u64, SafetyError> {
    reject_encrypted_xref_streams(objects, budget, control)?;
    let mut attachments = BTreeSet::new();
    let mut stray_references = BTreeSet::new();
    let mut inline_attachments = 0u64;
    for (id, object) in objects {
        let attachment =
            object.kind == Some(b"/Filespec") && embedded_attachment(object.dict, control)?;
        if attachment {
            attachments.insert(*id);
        }
        let mut lexer = Lexer {
            bytes: object.dict,
            position: 0,
        };
        let mut frames: Vec<DictionaryFrame> = Vec::new();
        let mut key = Rc::new(Vec::new());
        let mut previous: [&[u8]; 2] = [b"", b""];
        while let Some(token) = lexer.syntax_token(control)? {
            match token {
                b"<<" => {
                    let slot = attachment_slot(&key, &mut frames, object.dict, control)?;
                    #[cfg(test)]
                    crate::rich_content::pdf::lexer::SCAN_STEPS
                        .with(|steps| steps.set(steps.get() + 1));
                    frames.push(DictionaryFrame {
                        start: lexer.position - token.len(),
                        outer_key: key.clone(),
                        slot,
                        filespec: false,
                        file_attachment: None,
                    });
                }
                b">>" => {
                    if let Some(frame) = frames.pop() {
                        key = frame.outer_key;
                        if frame.filespec {
                            let dict = &object.dict[frame.start..lexer.position];
                            let embedded = frame.slot
                                && embedded_attachment(dict, control).or_else(|error| {
                                    if tolerated_content_error(&error) {
                                        Ok(false)
                                    } else {
                                        Err(error)
                                    }
                                })?;
                            if embedded {
                                inline_attachments += 1;
                            } else {
                                budget.external_action(PdfActionKind::ExternalFile)?;
                            }
                        }
                    }
                }
                b"R" => {
                    if let (Some(number), Some(generation)) =
                        (parse_u32(previous[0]), parse_u16(previous[1]))
                    {
                        if !attachment_slot(&key, &mut frames, object.dict, control)? {
                            stray_references.insert(ObjectId { number, generation });
                        }
                    }
                }
                _ => {}
            }
            previous = [previous[1], token];
            if let Some(name) = token.strip_prefix(b"/") {
                key = Rc::new(decoded_name(name)?);
                if key.as_slice() == b"Filespec" && attachment {
                    continue;
                }
                if token == b"/Filespec" && previous[0] == b"/Type" && frames.len() > 1 {
                    frames.last_mut().expect("nested dictionary").filespec = true;
                    continue;
                }
                if let Some(action) = action_kind(&key) {
                    budget.external_action(action)?;
                }
            }
        }
        if frames.iter().any(|frame| frame.filespec) {
            budget.external_action(PdfActionKind::ExternalFile)?;
        }
    }
    if !attachments.is_disjoint(&stray_references) {
        budget.external_action(PdfActionKind::ExternalFile)?;
    }
    Ok(attachments.len() as u64 + inline_attachments)
}

pub(super) struct DictionaryFrame {
    pub(super) start: usize,
    outer_key: Rc<Vec<u8>>,
    slot: bool,
    filespec: bool,
    pub(super) file_attachment: Option<bool>,
}
