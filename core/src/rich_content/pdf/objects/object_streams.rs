use super::*;

const MAX_EXTENDS_HOPS: usize = 8;
const MIN_HEADER_BYTES_PER_OBJECT: u64 = 4;
const MAX_MEMBER_BYTES: usize = 256 * 1024;
const OBJECT_STREAM_INFLATION_PER_FILE_BYTE: u64 = 8;
const OBJECT_STREAM_FLOOR_BYTES: u64 = 1024 * 1024;
const OBJECT_STREAM_CEILING_BYTES: u64 = 32 * 1024 * 1024;

pub(in crate::rich_content::pdf) struct Member {
    pub(in crate::rich_content::pdf) number: u32,
    start: usize,
    end: usize,
}

pub(in crate::rich_content::pdf) struct ObjectStream {
    pub(in crate::rich_content::pdf) id: ObjectId,
    pub(in crate::rich_content::pdf) position: usize,
    data: Vec<u8>,
    pub(in crate::rich_content::pdf) members: Vec<Member>,
}

impl ObjectStream {
    pub(in crate::rich_content::pdf) fn data(&self) -> &[u8] {
        &self.data
    }
}

pub(in crate::rich_content::pdf) fn decode_object_streams(
    objects: &BTreeMap<ObjectId, RawObject<'_>>,
    input_len: u64,
    budget: &mut PdfBudget<'_>,
    control: &WorkControl,
) -> Result<Vec<ObjectStream>, SafetyError> {
    let mut streams = Vec::new();
    let allowance = input_len
        .saturating_mul(OBJECT_STREAM_INFLATION_PER_FILE_BYTE)
        .saturating_add(OBJECT_STREAM_FLOOR_BYTES)
        .min(OBJECT_STREAM_CEILING_BYTES);
    let mut inflated = 0u64;
    for (id, object) in objects {
        if object.kind != Some(b"/ObjStm") {
            continue;
        }
        if id.generation != 0 {
            return Err(malformed(format!(
                "object stream {} {} R has a generation other than 0",
                id.number, id.generation
            )));
        }
        if object.stream.is_none() {
            return Err(malformed(format!(
                "object stream {} 0 R has no stream data",
                id.number
            )));
        }
        reject_extends(*id, objects, control)?;
        reject_unresolvable_decode_parameters(object, objects, id.number, control)?;
        let count = header_field(object, b"/N", id.number, control)?;
        let first = header_field(object, b"/First", id.number, control)?;
        if count
            .checked_mul(MIN_HEADER_BYTES_PER_OBJECT)
            .is_none_or(|needed| needed > first.saturating_add(1))
        {
            return Err(malformed(format!(
                "object stream {} 0 R declares {count} objects, which its /First of {first} bytes cannot hold",
                id.number
            )));
        }
        let mut data = Vec::new();
        let mut scope = budget.object_stream_scope(allowance.saturating_sub(inflated));
        decode_stream(
            object,
            StreamOrigin {
                object: id.number,
                page: None,
            },
            objects,
            &mut data,
            &mut scope,
            control,
        )?;
        inflated += data.len() as u64;
        let members = members(&data, count, first, id.number, budget, control)?;
        streams.push(ObjectStream {
            id: *id,
            position: object.position,
            data,
            members,
        });
    }
    Ok(streams)
}

pub(in crate::rich_content::pdf) fn join_object_streams<'a>(
    objects: &mut BTreeMap<ObjectId, RawObject<'a>>,
    streams: &'a [ObjectStream],
    control: &WorkControl,
) -> Result<(), SafetyError> {
    for stream in streams {
        for member in &stream.members {
            control.checkpoint()?;
            let id = ObjectId {
                number: member.number,
                generation: 0,
            };
            if objects
                .get(&id)
                .is_some_and(|existing| existing.position > stream.position)
            {
                continue;
            }
            let dict = trim_pdf_whitespace(&stream.data[member.start..member.end]);
            let kind = dictionary_entry(dict, b"/Type", control)?;
            objects.insert(
                id,
                RawObject {
                    dict,
                    kind,
                    stream: None,
                    position: stream.position,
                },
            );
        }
    }
    Ok(())
}

fn header_field(
    object: &RawObject<'_>,
    key: &[u8],
    stream: u32,
    control: &WorkControl,
) -> Result<u64, SafetyError> {
    dictionary_entry(object.dict, key, control)?
        .and_then(|value| integer_value(value).ok())
        .and_then(|value| u64::try_from(value).ok())
        .ok_or_else(|| {
            malformed(format!(
                "object stream {stream} 0 R has a missing or wrong {} entry",
                String::from_utf8_lossy(key)
            ))
        })
}

fn reject_extends(
    id: ObjectId,
    objects: &BTreeMap<ObjectId, RawObject<'_>>,
    control: &WorkControl,
) -> Result<(), SafetyError> {
    let extends_target = |current: ObjectId| -> Result<Option<ObjectId>, SafetyError> {
        objects
            .get(&current)
            .map(|object| dictionary_entry(object.dict, b"/Extends", control))
            .transpose()
            .map(|entry| entry.flatten().and_then(first_reference))
    };
    let Some(object) = objects.get(&id) else {
        return Ok(());
    };
    if !dictionary_has_key(object.dict, b"Extends", control)? {
        return Ok(());
    }
    let mut visited = BTreeSet::from([id]);
    let mut next = extends_target(id)?;
    for _ in 0..MAX_EXTENDS_HOPS {
        let Some(current) = next else {
            break;
        };
        if !visited.insert(current) {
            return Err(malformed(format!(
                "object stream {} 0 R has an /Extends chain that forms a cycle",
                id.number
            )));
        }
        next = extends_target(current)?;
    }
    Err(unsupported(format!(
        "object stream {} 0 R uses /Extends, which is outside the bounded PDF-1 subset",
        id.number
    )))
}

fn members(
    data: &[u8],
    count: u64,
    first: u64,
    stream: u32,
    budget: &mut PdfBudget<'_>,
    control: &WorkControl,
) -> Result<Vec<Member>, SafetyError> {
    let first = usize::try_from(first)
        .ok()
        .filter(|first| *first <= data.len())
        .ok_or_else(|| {
            malformed(format!(
                "object stream {stream} 0 R has a /First beyond its decoded data"
            ))
        })?;
    let body = &data[first..];
    let mut lexer = Lexer {
        bytes: &data[..first],
        position: 0,
    };
    let mut header = Vec::new();
    for _ in 0..count {
        budget.object(0)?;
        let number = lexer.syntax_token(control)?.and_then(parse_u32);
        let offset = lexer
            .syntax_token(control)?
            .filter(|token| token.iter().all(u8::is_ascii_digit))
            .and_then(|token| std::str::from_utf8(token).ok()?.parse::<usize>().ok());
        match (number, offset) {
            (Some(number), Some(_)) if number == stream => {
                return Err(malformed(format!(
                    "object stream {stream} 0 R lists its own object number among its objects"
                )))
            }
            (Some(number), Some(offset)) => header.push((number, offset)),
            _ => {
                return Err(malformed(format!(
                    "object stream {stream} 0 R has fewer than its /N of {count} object number and offset pairs"
                )))
            }
        }
    }
    if lexer.syntax_token(control)?.is_some() {
        return Err(malformed(format!(
            "object stream {stream} 0 R has more than its /N of {count} object number and offset pairs"
        )));
    }
    let mut numbers = BTreeSet::new();
    let mut members = Vec::new();
    for (index, (number, offset)) in header.iter().enumerate() {
        let end = header.get(index + 1).map_or(body.len(), |next| next.1);
        if *offset >= end || end > body.len() {
            return Err(malformed(format!(
                "object stream {stream} 0 R has object offsets that are out of order or beyond its data"
            )));
        }
        if end - offset > MAX_MEMBER_BYTES {
            return Err(SafetyError::limit(
                "pdf-budget",
                "object stream member bytes",
                (end - offset) as u64,
                MAX_MEMBER_BYTES as u64,
            ));
        }
        if !numbers.insert(*number) {
            return Err(malformed(format!(
                "object stream {stream} 0 R holds object {number} twice"
            )));
        }
        let mut value = Lexer {
            bytes: &body[..end],
            position: *offset,
        };
        value.skip_value(control, 0).map_err(|error| {
            if tolerated_content_error(&error) {
                malformed(format!(
                    "object stream {stream} 0 R has an offset that points inside another object"
                ))
            } else {
                error
            }
        })?;
        let rest = trim_pdf_whitespace(&body[value.position..end]);
        if rest.starts_with(b"stream") {
            return Err(malformed(format!(
                "object stream {stream} 0 R holds a stream object, which the PDF specification does not allow"
            )));
        }
        if !rest.is_empty() {
            return Err(malformed(format!(
                "object stream {stream} 0 R has an offset that points inside another object"
            )));
        }
        members.push(Member {
            number: *number,
            start: first + offset,
            end: first + end,
        });
    }
    if header.first().is_some_and(|(_, offset)| *offset > 0)
        && !trim_pdf_whitespace(&body[..header[0].1]).is_empty()
    {
        return Err(malformed(format!(
            "object stream {stream} 0 R has bytes before its first object"
        )));
    }
    Ok(members)
}

pub(in crate::rich_content::pdf) fn reject_unresolvable_decode_parameters(
    object: &RawObject<'_>,
    objects: &BTreeMap<ObjectId, RawObject<'_>>,
    stream: u32,
    control: &WorkControl,
) -> Result<(), SafetyError> {
    let Some(value) = dictionary_entry(object.dict, b"/DecodeParms", control)? else {
        return Ok(());
    };
    let mut lexer = Lexer {
        bytes: value,
        position: 0,
    };
    let mut previous: [&[u8]; 2] = [b"", b""];
    while let Some(token) = lexer.syntax_token(control)? {
        if token == b"R" {
            if let (Some(number), Some(generation)) =
                (parse_u32(previous[0]), parse_u16(previous[1]))
            {
                if !objects.contains_key(&ObjectId { number, generation }) {
                    return Err(malformed(format!(
                        "stream {stream} 0 R keeps its /DecodeParms in an object that is missing or inside an object stream"
                    )));
                }
            }
        }
        previous = [previous[1], token];
    }
    Ok(())
}
