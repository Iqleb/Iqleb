use super::*;

pub(in crate::rich_content::pdf) fn scan_objects<'a>(
    bytes: &'a [u8],
    budget: &mut PdfBudget<'_>,
    control: &WorkControl,
) -> Result<BTreeMap<ObjectId, RawObject<'a>>, SafetyError> {
    let mut objects = BTreeMap::new();
    let mut pending = Vec::new();
    let mut position = 0usize;
    while let Some((id, body_start)) = object_header(bytes, position, control)? {
        let mut lexer = Lexer {
            bytes,
            position: body_start,
        };
        let mut recent = [(0usize, false); 2];
        let (dict_end, stream) = loop {
            let end = lexer.position;
            match lexer.syntax_token(control)? {
                Some(b"endobj") => break (end, None),
                Some(b"obj") if recent[0].1 && recent[1].1 => {
                    lexer.position = recent[0].0;
                    break (recent[0].0, None);
                }
                Some(b"stream") => {
                    let dict = &bytes[body_start..end];
                    let (data, length) = stream_data(&mut lexer, dict, control)?;
                    pending.extend(length.map(|length| (id, length)));
                    break (end, Some(data));
                }
                Some(token) => {
                    let start = lexer.position - token.len();
                    recent = [recent[1], (start, token.iter().all(u8::is_ascii_digit))];
                }
                None => return Err(malformed("indirect object has no endobj marker")),
            }
        };
        budget.object((lexer.position - body_start) as u64)?;
        let dict = trim_pdf_whitespace(&bytes[body_start..dict_end]);
        let kind = dictionary_entry(dict, b"/Type", control)?;
        objects.insert(
            id,
            RawObject {
                dict,
                kind,
                stream,
                position: body_start,
            },
        );
        position = lexer.position;
    }
    if objects.is_empty() {
        return Err(malformed("PDF contains no indirect objects"));
    }
    for (id, length) in pending {
        let declared = objects
            .get(&length.object)
            .and_then(|object| integer_value(object.dict).ok())
            .and_then(|value| usize::try_from(value).ok())
            .and_then(|value| length.start.checked_add(value))
            .filter(|end| {
                *end <= length.end
                    && matches!(&bytes[*end..length.end], b"" | b"\n" | b"\r" | b"\r\n")
            });
        if let (Some(end), Some(object)) = (declared, objects.get_mut(&id)) {
            object.stream = Some(&bytes[length.start..end]);
        }
    }
    Ok(objects)
}

pub(super) struct IndirectLength {
    object: ObjectId,
    start: usize,
    end: usize,
}

pub(super) fn object_header(
    bytes: &[u8],
    from: usize,
    control: &WorkControl,
) -> Result<Option<(ObjectId, usize)>, SafetyError> {
    let mut position = from;
    while let Some(relative) = find_subslice_checked(&bytes[position..], b"obj", control)? {
        let keyword = position + relative;
        position = keyword + b"obj".len();
        let generation_end = run_start(bytes, keyword, u8::is_ascii_whitespace);
        let generation_start = run_start(bytes, generation_end, u8::is_ascii_digit);
        let number_end = run_start(bytes, generation_start, u8::is_ascii_whitespace);
        let number_start = run_start(bytes, number_end, u8::is_ascii_digit);
        if generation_end < keyword
            && generation_start < generation_end
            && number_end < generation_start
            && number_start < number_end
            && bytes
                .get(position)
                .is_none_or(|byte| is_pdf_delimiter(*byte))
            && number_start
                .checked_sub(1)
                .is_none_or(|before| is_pdf_delimiter(bytes[before]))
        {
            let number = parse_u32(&bytes[number_start..number_end])
                .ok_or_else(|| malformed("invalid indirect object number"))?;
            let generation = parse_u16(&bytes[generation_start..generation_end])
                .ok_or_else(|| malformed("invalid indirect object generation"))?;
            return Ok(Some((ObjectId { number, generation }, position)));
        }
    }
    Ok(None)
}

pub(super) fn run_start(bytes: &[u8], end: usize, member: fn(&u8) -> bool) -> usize {
    bytes[..end]
        .iter()
        .rposition(|byte| !member(byte))
        .map_or(0, |index| index + 1)
}

pub(super) fn stream_data<'a>(
    lexer: &mut Lexer<'a>,
    dict: &[u8],
    control: &WorkControl,
) -> Result<(&'a [u8], Option<IndirectLength>), SafetyError> {
    let bytes = lexer.bytes;
    let start = match &bytes[lexer.position..] {
        [b'\r', b'\n', ..] => lexer.position + 2,
        [b'\n' | b'\r', ..] => lexer.position + 1,
        _ => return Err(unsupported_content("stream marker must end a PDF line")),
    };
    let declared_end = dictionary_integer(dict, b"/Length", control)
        .ok()
        .flatten()
        .and_then(|length| usize::try_from(length).ok())
        .and_then(|length| start.checked_add(length))
        .filter(|end| {
            bytes
                .get(*end..)
                .is_some_and(|rest| marker_follows(rest, b"endstream"))
        });
    let (end, data_end, indirect) = match declared_end {
        Some(end) => (end, end, None),
        None => {
            let missing = || unsupported_content("stream object has no endstream marker");
            let mut from = start;
            let end = loop {
                let at = find_subslice_checked(&bytes[from..], b"endstream", control)?
                    .map(|relative| from + relative)
                    .ok_or_else(missing)?;
                from = at + b"endstream".len();
                if marker_follows(&bytes[from..], b"endobj") {
                    break at;
                }
            };
            if find_line_marker(&bytes[start..end], b"endobj", control)?.is_some() {
                return Err(missing());
            }
            let indirect = dictionary_entry(dict, b"/Length", control)?
                .and_then(first_reference)
                .map(|object| IndirectLength { object, start, end });
            (
                end,
                start + trim_pdf_line_end(&bytes[start..end]).len(),
                indirect,
            )
        }
    };
    lexer.position = end;
    lexer.syntax_token(control)?;
    let after = lexer.position;
    match lexer.syntax_token(control)? {
        Some(b"endobj") => {}
        Some(b"xref" | b"trailer" | b"startxref") => lexer.position = after,
        Some(_) if header_follows(bytes, after, control)? => lexer.position = after,
        Some(_) => return Err(unsupported_content("unexpected bytes after endstream")),
        None => return Err(malformed("indirect object has no endobj marker")),
    }
    Ok((&bytes[start..data_end], indirect))
}

pub(super) fn header_follows(
    bytes: &[u8],
    position: usize,
    control: &WorkControl,
) -> Result<bool, SafetyError> {
    let mut lexer = Lexer { bytes, position };
    let mut numbers = 0;
    while numbers < 2 {
        match lexer.syntax_token(control)? {
            Some(token) if token.iter().all(u8::is_ascii_digit) => numbers += 1,
            _ => return Ok(false),
        }
    }
    Ok(lexer.syntax_token(control)? == Some(b"obj"))
}

pub(super) fn marker_follows(bytes: &[u8], marker: &[u8]) -> bool {
    let skipped = bytes
        .iter()
        .take_while(|byte| is_pdf_whitespace(**byte))
        .count();
    bytes[skipped..]
        .strip_prefix(marker)
        .is_some_and(|rest| rest.first().is_none_or(|byte| is_pdf_delimiter(*byte)))
}
