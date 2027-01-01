use super::*;

pub(in crate::rich_content::pdf) fn decode_stream<'a>(
    object: &RawObject<'a>,
    origin: StreamOrigin,
    objects: &BTreeMap<ObjectId, RawObject<'a>>,
    decoded: &mut Vec<u8>,
    budget: &mut PdfBudget<'_>,
    control: &WorkControl,
) -> Result<(), SafetyError> {
    let source = object
        .stream
        .ok_or_else(|| unsupported_content("Contents does not reference a stream"))?;
    let filters = stream_filters(dictionary_value(object.dict, b"/Filter", control)?, control)?;
    let Some((last, leading)) = filters.split_last() else {
        let source_len = source.len() as u64;
        budget.decoded_stream_chunk(source_len, 0, source_len)?;
        budget.retain(source_len)?;
        decoded.extend_from_slice(source);
        return Ok(());
    };
    let parameters = match decode_parameters(
        dictionary_value(object.dict, b"/DecodeParms", control)?,
        filters.len(),
        objects,
        budget,
        control,
    ) {
        Err(error) if tolerated_content_error(&error) => vec![None; filters.len()],
        parameters => parameters?,
    };
    let mut current = Cow::Borrowed(source);
    for (filter, parameters) in leading.iter().zip(&parameters) {
        let mut next = Vec::new();
        decode_stage(
            *filter,
            origin,
            *parameters,
            &current,
            &mut next,
            budget,
            control,
        )?;
        current = Cow::Owned(next);
    }
    decode_stage(
        *last,
        origin,
        parameters[leading.len()],
        &current,
        decoded,
        budget,
        control,
    )
}

pub(super) fn decode_parameters<'a>(
    value: Option<&'a [u8]>,
    filters: usize,
    objects: &BTreeMap<ObjectId, RawObject<'a>>,
    budget: &mut PdfBudget<'_>,
    control: &WorkControl,
) -> Result<Vec<Option<&'a [u8]>>, SafetyError> {
    let mut entries = Vec::new();
    match parameter_object(value, objects, budget, control)? {
        Some(root) if root.starts_with(b"[") => {
            let mut lexer = Lexer {
                bytes: root,
                position: 1,
            };
            while entries.len() < filters {
                lexer.skip_whitespace_and_comments(control)?;
                let start = lexer.position;
                if matches!(lexer.syntax_token(control)?, Some(b"]") | None) {
                    break;
                }
                lexer.position = start;
                lexer.skip_value(control, 0)?;
                let entry =
                    parameter_object(Some(&root[start..lexer.position]), objects, budget, control)?;
                entries.push(entry.filter(|entry| entry.starts_with(b"<<")));
            }
        }
        root => entries.push(root),
    }
    entries.resize(filters, None);
    Ok(entries)
}

pub(super) fn parameter_object<'a>(
    value: Option<&'a [u8]>,
    objects: &BTreeMap<ObjectId, RawObject<'a>>,
    budget: &mut PdfBudget<'_>,
    control: &WorkControl,
) -> Result<Option<&'a [u8]>, SafetyError> {
    let Some(value) = value.map(trim_pdf_whitespace) else {
        return Ok(None);
    };
    if value.starts_with(b"<<") || value.starts_with(b"[") {
        return Ok(Some(value));
    }
    let mut lexer = Lexer {
        bytes: value,
        position: 0,
    };
    let number = lexer.syntax_token(control)?.and_then(parse_u32);
    let generation = lexer.syntax_token(control)?.and_then(parse_u16);
    let (Some(number), Some(generation), Some(b"R")) =
        (number, generation, lexer.syntax_token(control)?)
    else {
        return Ok(None);
    };
    let _guard = budget.resolve(PdfObjectRef::new(number, generation))?;
    Ok(objects
        .get(&ObjectId { number, generation })
        .map(|object| object.dict)
        .filter(|body| body.starts_with(b"<<") || body.starts_with(b"[")))
}
