pub(super) struct Header {
    pub pts: Option<u64>,
    pub dts: Option<u64>,
    pub scrambled: bool,
    pub payload_start: usize,
}

pub(super) fn has_header(stream_id: u8) -> bool {
    !matches!(
        stream_id,
        0xBC | 0xBE | 0xBF | 0xF0 | 0xF1 | 0xF2 | 0xF8 | 0xFF
    )
}

pub(super) fn timestamp(bytes: &[u8]) -> Option<u64> {
    let field = bytes.get(..5)?;
    Some(
        (u64::from((field[0] >> 1) & 7) << 30)
            | (u64::from(field[1]) << 22)
            | (u64::from(field[2] >> 1) << 15)
            | (u64::from(field[3]) << 7)
            | u64::from(field[4] >> 1),
    )
}

pub(super) fn mpeg2_header(after_length: &[u8]) -> Option<Header> {
    let flags = *after_length.first()?;
    if flags >> 6 != 2 {
        return None;
    }
    let timing = *after_length.get(1)? >> 6;
    let length = usize::from(*after_length.get(2)?);
    let fields = after_length.get(3..3 + length)?;
    let (pts, dts) = match timing {
        2 => (timestamp(fields), None),
        3 => (timestamp(fields), timestamp(fields.get(5..)?)),
        _ => (None, None),
    };
    Some(Header {
        pts,
        dts,
        scrambled: (flags >> 4) & 3 != 0,
        payload_start: 3 + length,
    })
}

pub(super) fn mpeg1_header(after_length: &[u8]) -> Option<Header> {
    let mut index = 0;
    while *after_length.get(index)? == 0xFF {
        index += 1;
    }
    if after_length[index] >> 6 == 1 {
        index += 2;
    }
    let first = *after_length.get(index)?;
    let (pts, dts, used) = match first >> 4 {
        2 => (timestamp(after_length.get(index..)?), None, 5),
        3 => (
            timestamp(after_length.get(index..)?),
            timestamp(after_length.get(index + 5..)?),
            10,
        ),
        _ => (None, None, 1),
    };
    Some(Header {
        pts,
        dts,
        scrambled: false,
        payload_start: index + used,
    })
}
