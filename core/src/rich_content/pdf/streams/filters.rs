use super::*;

#[derive(Clone, Copy)]
pub(in crate::rich_content::pdf) enum StreamFilter {
    Flate,
    Ascii85,
    AsciiHex,
}

pub(super) fn stream_filters(
    value: Option<&[u8]>,
    control: &WorkControl,
) -> Result<Vec<StreamFilter>, SafetyError> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let mut lexer = Lexer {
        bytes: value,
        position: 0,
    };
    let first = lexer.syntax_token(control)?;
    let array = first == Some(b"[");
    let mut token = if array {
        lexer.syntax_token(control)?
    } else {
        first
    };
    let mut filters = Vec::new();
    let mut closed = !array;
    while let Some(name) = token {
        if array && name == b"]" {
            closed = true;
            break;
        }
        if filters.len() >= MAX_STREAM_FILTERS {
            return Err(SafetyError::limit(
                "pdf-budget",
                "stream filters",
                filters.len() as u64 + 1,
                MAX_STREAM_FILTERS as u64,
            ));
        }
        filters.push(match name {
            b"/FlateDecode" => StreamFilter::Flate,
            b"/ASCII85Decode" => StreamFilter::Ascii85,
            b"/ASCIIHexDecode" => StreamFilter::AsciiHex,
            _ => {
                let name: String = String::from_utf8_lossy(name)
                    .chars()
                    .filter(|character| !character.is_control())
                    .take(64)
                    .collect();
                return Err(unsupported_content(format!(
                    "unsupported Contents stream filter {name}; only /FlateDecode, /ASCII85Decode and /ASCIIHexDecode are read"
                )));
            }
        });
        if !array {
            break;
        }
        token = lexer.syntax_token(control)?;
    }
    if !closed || lexer.syntax_token(control)?.is_some() {
        return Err(unsupported_content("invalid Contents stream filter value"));
    }
    Ok(filters)
}

pub(in crate::rich_content::pdf) fn decode_stage(
    filter: StreamFilter,
    origin: StreamOrigin,
    parameters: Option<&[u8]>,
    input: &[u8],
    out: &mut Vec<u8>,
    budget: &mut PdfBudget<'_>,
    control: &WorkControl,
) -> Result<(), SafetyError> {
    let mut sink = StreamSink {
        start: out.len(),
        charged: out.len(),
        out,
        source_len: input.len() as u64,
        budget,
    };
    match filter {
        StreamFilter::Flate => decode_flate(
            input,
            origin,
            Predictor::new(parameters, control)?,
            &mut sink,
            control,
        )?,
        StreamFilter::Ascii85 => decode_ascii85(input, &mut sink, control)?,
        StreamFilter::AsciiHex => decode_ascii_hex(input, &mut sink, control)?,
    }
    sink.finish()
}

pub(super) fn ascii85_group(digits: &[u8; 5]) -> Result<[u8; 4], SafetyError> {
    let value = digits
        .iter()
        .fold(0u64, |value, digit| value * 85 + u64::from(*digit));
    u32::try_from(value)
        .map(u32::to_be_bytes)
        .map_err(|_| unsupported_content("ASCII85 group exceeds 2^32-1"))
}

pub(super) fn decode_ascii85(
    input: &[u8],
    sink: &mut StreamSink<'_, '_>,
    control: &WorkControl,
) -> Result<(), SafetyError> {
    let mut group = [0u8; 5];
    let mut count = 0usize;
    let mut bytes = input.iter().enumerate();
    while let Some((index, &byte)) = bytes.next() {
        if index % DECODE_CHUNK_BYTES == 0 {
            control.checkpoint()?;
        }
        match byte {
            byte if is_pdf_whitespace(byte) => {}
            b'z' if count == 0 => sink.extend(&[0; 4])?,
            b'!'..=b'u' => {
                group[count] = byte - b'!';
                count += 1;
                if count == 5 {
                    sink.extend(&ascii85_group(&group)?)?;
                    count = 0;
                }
            }
            b'~' if bytes.next().map(|(_, byte)| *byte) == Some(b'>') => {
                return match count {
                    0 => Ok(()),
                    1 => Err(unsupported_content("ASCII85 stream ends with a lone digit")),
                    _ => {
                        let mut padded = [84u8; 5];
                        padded[..count].copy_from_slice(&group[..count]);
                        sink.extend(&ascii85_group(&padded)?[..count - 1])
                    }
                };
            }
            _ => {
                return Err(unsupported_content(
                    "a PDF stream holds damaged ASCII85 data",
                ))
            }
        }
    }
    Err(unsupported_content("ASCII85 stream has no ~> terminator"))
}

pub(super) fn decode_ascii_hex(
    input: &[u8],
    sink: &mut StreamSink<'_, '_>,
    control: &WorkControl,
) -> Result<(), SafetyError> {
    let mut high = None;
    for (index, &byte) in input.iter().enumerate() {
        if index % DECODE_CHUNK_BYTES == 0 {
            control.checkpoint()?;
        }
        let digit = match byte {
            byte if is_pdf_whitespace(byte) => continue,
            b'>' => {
                return match high {
                    Some(high) => sink.extend(&[high << 4]),
                    None => Ok(()),
                };
            }
            b'0'..=b'9' => byte - b'0',
            b'a'..=b'f' => byte - b'a' + 10,
            b'A'..=b'F' => byte - b'A' + 10,
            _ => return Err(unsupported_content("invalid ASCIIHex content stream")),
        };
        high = match high {
            Some(high) => {
                sink.extend(&[high << 4 | digit])?;
                None
            }
            None => Some(digit),
        };
    }
    Err(unsupported_content("ASCIIHex stream has no > terminator"))
}
