use super::*;

pub(in crate::rich_content::pdf) fn decode_page_contents(
    value: &[u8],
    assembly: &mut PdfAssembly<'_, '_>,
) -> Result<Rc<Vec<u8>>, SafetyError> {
    let mut value = value;
    let mut array_guard = None;
    if !value.starts_with(b"[") {
        if let Some(id) = first_reference(value) {
            if let Some(array) = assembly
                .objects
                .get(&id)
                .map(|object| object.dict)
                .filter(|dict| dict.starts_with(b"["))
            {
                array_guard = Some(
                    assembly
                        .budget
                        .resolve(PdfObjectRef::new(id.number, id.generation))?,
                );
                value = array;
            }
        }
    }
    let _array_guard = array_guard;
    let mut lexer = Lexer {
        bytes: value,
        position: 0,
    };
    let mut token = lexer.syntax_token(assembly.control)?;
    let array = token == Some(b"[");
    if array {
        token = lexer.syntax_token(assembly.control)?;
    }
    let mut parts = Vec::new();
    loop {
        if array && token == Some(b"]") {
            break;
        }
        let number = token
            .and_then(parse_u32)
            .ok_or_else(|| unsupported_content("Contents must contain stream references"))?;
        let generation = lexer
            .syntax_token(assembly.control)?
            .and_then(parse_u16)
            .ok_or_else(|| unsupported_content("invalid Contents reference generation"))?;
        if lexer.syntax_token(assembly.control)? != Some(b"R") {
            return Err(unsupported_content("invalid Contents reference marker"));
        }
        let id = ObjectId { number, generation };
        let _guard = assembly
            .budget
            .resolve(PdfObjectRef::new(number, generation))?;
        parts.push(content_stream(id, assembly)?);
        if !array {
            break;
        }
        token = lexer.syntax_token(assembly.control)?;
    }
    if lexer.syntax_token(assembly.control)?.is_some() {
        return Err(unsupported_content("unexpected bytes after Contents value"));
    }
    let decoded = match parts.as_slice() {
        [only] => only.clone(),
        _ => {
            let mut joined = Vec::new();
            for part in &parts {
                if !joined.is_empty() && joined.last() != Some(&b'\n') {
                    assembly.budget.retain(1)?;
                    joined.push(b'\n');
                }
                joined.extend_from_slice(part);
            }
            Rc::new(joined)
        }
    };
    assembly.budget.interpreted(decoded.len() as u64)?;
    Ok(decoded)
}

pub(super) fn content_stream(
    id: ObjectId,
    assembly: &mut PdfAssembly<'_, '_>,
) -> Result<Rc<Vec<u8>>, SafetyError> {
    if let Some(cached) = assembly.content_streams.get(&id) {
        return Ok(cached.clone());
    }
    let objects = assembly.objects;
    let object = objects
        .get(&id)
        .ok_or_else(|| unsupported_content("Contents stream reference is missing"))?;
    let mut decoded = Vec::new();
    decode_stream(
        object,
        StreamOrigin {
            object: id.number,
            page: Some(assembly.page),
        },
        objects,
        &mut decoded,
        &mut assembly.budget,
        assembly.control,
    )?;
    let decoded = Rc::new(decoded);
    if decoded.len() <= MAX_CACHED_CONTENT_BYTES {
        if assembly.content_stream_bytes + decoded.len() > MAX_CACHED_CONTENT_BYTES {
            assembly.content_streams.clear();
            assembly.content_stream_bytes = 0;
        }
        assembly.content_stream_bytes += decoded.len();
        assembly.content_streams.insert(id, decoded.clone());
    }
    Ok(decoded)
}
