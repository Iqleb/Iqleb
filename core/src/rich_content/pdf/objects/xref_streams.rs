use super::*;

const MAX_FIELD_WIDTH: u64 = 8;
const WIDTH_FIELDS: usize = 3;
const ENTRY_CHECK_INTERVAL: u64 = 4096;

pub(in crate::rich_content::pdf) fn check_xref_streams(
    objects: &BTreeMap<ObjectId, RawObject<'_>>,
    streams: &[ObjectStream],
    budget: &mut PdfBudget<'_>,
    control: &WorkControl,
) -> Result<(), SafetyError> {
    if streams.is_empty() {
        return Ok(());
    }
    let mut compressed = 0u64;
    let by_number: BTreeMap<u32, &ObjectStream> = streams
        .iter()
        .map(|stream| (stream.id.number, stream))
        .collect();
    for (id, object) in objects {
        if object.kind != Some(b"/XRef") {
            continue;
        }
        let invalid = |reason: &str| {
            malformed(format!(
                "cross-reference stream {} {} R {reason}",
                id.number, id.generation
            ))
        };
        if object.stream.is_none() {
            return Err(invalid("has no stream data"));
        }
        reject_unresolvable_decode_parameters(object, objects, id.number, control)?;
        let widths = integer_array(
            dictionary_entry(object.dict, b"/W", control)?,
            WIDTH_FIELDS,
            "cross-reference width fields",
            control,
        )?
        .filter(|widths| {
            widths.len() == WIDTH_FIELDS && widths.iter().all(|w| *w <= MAX_FIELD_WIDTH)
        })
        .filter(|widths| widths.iter().sum::<u64>() > 0)
        .ok_or_else(|| invalid("has a missing or invalid /W"))?;
        let size = dictionary_integer(object.dict, b"/Size", control)
            .ok()
            .flatten()
            .and_then(|size| u64::try_from(size).ok())
            .ok_or_else(|| invalid("has a missing or invalid /Size"))?;
        let index = match dictionary_entry(object.dict, b"/Index", control)? {
            Some(value) => {
                let pairs_limit = usize::try_from(budget.object_limit())
                    .unwrap_or(usize::MAX)
                    .saturating_mul(2);
                let index = integer_array(
                    Some(value),
                    pairs_limit,
                    "cross-reference index numbers",
                    control,
                )?
                .filter(|index| index.len() % 2 == 0)
                .ok_or_else(|| invalid("has an invalid /Index"))?;
                budget.retain(index.len() as u64 * std::mem::size_of::<u64>() as u64)?;
                index
            }
            None => vec![0, size],
        };
        let entries = index
            .chunks(2)
            .try_fold(0u64, |total, pair| total.checked_add(pair[1]))
            .ok_or_else(|| invalid("has an invalid /Index"))?;
        let width = widths.iter().sum::<u64>() as usize;
        let mut data = Vec::new();
        decode_stream(
            object,
            StreamOrigin {
                object: id.number,
                page: None,
            },
            objects,
            &mut data,
            budget,
            control,
        )?;
        if (entries as usize)
            .checked_mul(width)
            .is_none_or(|needed| needed > data.len())
        {
            return Err(invalid("is shorter than its /W and /Index declare"));
        }
        let mut position = 0usize;
        let mut seen = 0u64;
        for pair in index.chunks(2) {
            for offset in 0..pair[1] {
                seen += 1;
                if seen.is_multiple_of(ENTRY_CHECK_INTERVAL) {
                    control.checkpoint()?;
                }
                let mut fields = [0u64; 3];
                for (field, width) in fields.iter_mut().zip(&widths) {
                    let end = position + *width as usize;
                    *field = data[position..end]
                        .iter()
                        .fold(0u64, |value, byte| (value << 8) | u64::from(*byte));
                    position = end;
                }
                let kind = if widths[0] == 0 { 1 } else { fields[0] };
                if kind != 2 {
                    continue;
                }
                compressed += 1;
                budget.compressed_entries(compressed)?;
                let number = pair[0].saturating_add(offset);
                check_compressed_entry(number, fields[1], fields[2], object.position, &by_number)?;
            }
        }
    }
    Ok(())
}

fn check_compressed_entry(
    number: u64,
    stream: u64,
    index: u64,
    xref_position: usize,
    by_number: &BTreeMap<u32, &ObjectStream>,
) -> Result<(), SafetyError> {
    let holder = u32::try_from(stream)
        .ok()
        .and_then(|stream| by_number.get(&stream))
        .ok_or_else(|| {
            malformed(format!(
                "cross-reference entry for object {number} names object {stream}, which is not an object stream"
            ))
        })?;
    if holder.position > xref_position {
        return Ok(());
    }
    let holds = usize::try_from(index)
        .ok()
        .and_then(|index| holder.members.get(index))
        .is_some_and(|member| u64::from(member.number) == number);
    if holds {
        Ok(())
    } else {
        Err(malformed(format!(
            "cross-reference entry for object {number} points at index {index} of object stream {stream}, which does not hold that object"
        )))
    }
}

fn integer_array(
    value: Option<&[u8]>,
    limit: usize,
    resource: &'static str,
    control: &WorkControl,
) -> Result<Option<Vec<u64>>, SafetyError> {
    let Some(value) = value else {
        return Ok(None);
    };
    let mut lexer = Lexer {
        bytes: value,
        position: 0,
    };
    if lexer.syntax_token(control)? != Some(b"[") {
        return Ok(None);
    }
    let mut numbers = Vec::new();
    loop {
        match lexer.syntax_token(control)? {
            Some(b"]") => return Ok(Some(numbers)),
            Some(token) if token.iter().all(u8::is_ascii_digit) => {
                let Some(number) = std::str::from_utf8(token).ok().and_then(|t| t.parse().ok())
                else {
                    return Ok(None);
                };
                if numbers.len() == limit {
                    return Err(SafetyError::limit(
                        "pdf-budget",
                        resource,
                        limit as u64 + 1,
                        limit as u64,
                    ));
                }
                numbers.push(number);
            }
            _ => return Ok(None),
        }
    }
}
