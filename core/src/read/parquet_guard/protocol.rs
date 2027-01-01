use std::fmt;

pub(super) const MAX_SKIP_DEPTH: u8 = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TType {
    Stop,
    Bool,
    I08,
    I16,
    I32,
    I64,
    Double,
    String,
    Struct,
    List,
    Set,
    Map,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ErrorKind {
    InvalidData,
    DepthLimit,
    NotImplemented,
    Unknown,
    EndOfFile,
}

#[derive(Debug)]
pub(super) struct WireError {
    pub(super) kind: ErrorKind,
}

pub(super) const INVALID: WireError = WireError {
    kind: ErrorKind::InvalidData,
};

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.kind {
            ErrorKind::InvalidData => "bad data",
            ErrorKind::DepthLimit => "maximum skip depth reached",
            ErrorKind::NotImplemented => "not implemented",
            ErrorKind::Unknown => "protocol error",
            ErrorKind::EndOfFile => "end of file",
        })
    }
}

pub(super) type WireResult<T> = Result<T, WireError>;

pub(super) fn struct_fields<T>(
    protocol: &mut SliceProtocol<'_>,
    mut on_field: impl FnMut(&mut SliceProtocol<'_>, TType, i16) -> WireResult<Option<T>>,
) -> WireResult<Option<T>> {
    protocol.read_struct_begin();
    let mut found = None;
    loop {
        let (wire, id) = protocol.read_field_begin()?;
        if wire == TType::Stop {
            break;
        }
        match on_field(protocol, wire, id)? {
            Some(value) => found = Some(value),
            None => skip_value(protocol, wire, MAX_SKIP_DEPTH)?,
        }
    }
    protocol.read_struct_end();
    Ok(found)
}

pub(super) fn struct_list<T>(
    protocol: &mut SliceProtocol<'_>,
    mut on_element: impl FnMut(&mut SliceProtocol<'_>) -> WireResult<T>,
) -> WireResult<Vec<T>> {
    let (_, count) = protocol.read_list_set_begin()?;
    (0..count).map(|_| on_element(protocol)).collect()
}

pub(super) fn is_truncated(e: &WireError) -> bool {
    e.kind == ErrorKind::EndOfFile
}

pub(super) fn skip_value(
    protocol: &mut SliceProtocol,
    field_type: TType,
    depth: u8,
) -> WireResult<()> {
    if depth == 0 {
        return Err(WireError {
            kind: ErrorKind::DepthLimit,
        });
    }
    match field_type {
        TType::Bool => protocol.read_bool().map(|_| ()),
        TType::I08 => protocol.read_i8().map(|_| ()),
        TType::I16 => protocol.read_i16().map(|_| ()),
        TType::I32 => protocol.read_i32().map(|_| ()),
        TType::I64 => protocol.read_i64().map(|_| ()),
        TType::Double => protocol.read_double().map(|_| ()),
        TType::String => protocol.skip_bytes(),
        TType::Struct => {
            protocol.read_struct_begin();
            loop {
                let (child_type, _id) = protocol.read_field_begin()?;
                if child_type == TType::Stop {
                    break;
                }
                skip_value(protocol, child_type, depth - 1)?;
            }
            protocol.read_struct_end();
            Ok(())
        }
        TType::List => {
            let (element_type, count) = protocol.read_list_set_begin()?;
            for _ in 0..count {
                skip_value(protocol, element_type, depth - 1)?;
            }
            Ok(())
        }
        TType::Stop => Err(WireError {
            kind: ErrorKind::Unknown,
        }),
        TType::Set | TType::Map => Err(WireError {
            kind: ErrorKind::NotImplemented,
        }),
    }
}

pub(super) struct SliceProtocol<'a> {
    pub(super) buf: &'a [u8],
    last_read_field_id: i16,
    read_field_id_stack: Vec<i16>,
    pub(super) pending_read_bool_value: Option<bool>,
    pub(super) encrypted: bool,
    pub(super) tolerant: bool,
}

impl<'a> SliceProtocol<'a> {
    pub(super) fn new(buf: &'a [u8]) -> Self {
        Self {
            buf,
            last_read_field_id: 0,
            read_field_id_stack: Vec::with_capacity(16),
            pending_read_bool_value: None,
            encrypted: false,
            tolerant: false,
        }
    }

    fn read_vlq(&mut self) -> WireResult<u64> {
        let mut in_progress: u64 = 0;
        for i in 0..10 {
            let byte = self.read_byte()?;
            in_progress |= ((byte & 0x7F) as u64) << (i * 7);
            if byte & 0x80 == 0 {
                return Ok(in_progress);
            }
        }
        Err(INVALID)
    }

    fn read_zig_zag(&mut self) -> WireResult<i64> {
        let val = self.read_vlq()?;
        Ok((val >> 1) as i64 ^ -((val & 1) as i64))
    }

    pub(super) fn read_list_set_begin(&mut self) -> WireResult<(TType, i32)> {
        let header = self.read_byte()?;
        let element_type = collection_u8_to_type(header & 0x0F)?;

        let possible_element_count = (header & 0xF0) >> 4;
        let element_count = if possible_element_count != 15 {
            possible_element_count as i32
        } else {
            let raw = self.read_vlq()?;
            i32::try_from(raw).map_err(|_| INVALID)?
        };

        Ok((element_type, element_count))
    }

    pub(super) fn read_struct_begin(&mut self) {
        self.read_field_id_stack.push(self.last_read_field_id);
        self.last_read_field_id = 0;
    }

    pub(super) fn read_struct_end(&mut self) {
        self.last_read_field_id = self
            .read_field_id_stack
            .pop()
            .expect("read_struct_begin always pushes before read_struct_end pops");
    }

    pub(super) fn read_field_begin(&mut self) -> WireResult<(TType, i16)> {
        let field_type = self.read_byte()?;
        let field_delta = (field_type & 0xF0) >> 4;
        let field_type = match field_type & 0x0F {
            0x01 => {
                self.pending_read_bool_value = Some(true);
                Ok(TType::Bool)
            }
            0x02 => {
                self.pending_read_bool_value = Some(false);
                Ok(TType::Bool)
            }
            ttu8 => u8_to_type(ttu8),
        }?;

        if field_type == TType::Stop {
            return Ok((TType::Stop, 0));
        }

        if field_delta != 0 {
            self.last_read_field_id = self
                .last_read_field_id
                .checked_add(field_delta as i16)
                .ok_or(INVALID)?;
        } else {
            self.last_read_field_id = self.read_i16()?;
        }

        Ok((field_type, self.last_read_field_id))
    }

    fn read_bool(&mut self) -> WireResult<bool> {
        match self.pending_read_bool_value.take() {
            Some(b) => Ok(b),
            None => {
                let b = self.read_byte()?;
                match b {
                    0x01 => Ok(true),
                    0x00 | 0x02 => Ok(false),
                    _ => Err(INVALID),
                }
            }
        }
    }

    fn skip_bytes(&mut self) -> WireResult<()> {
        self.read_bytes().map(|_| ())
    }

    pub(super) fn read_bytes(&mut self) -> WireResult<&'a [u8]> {
        let len = self.read_vlq()? as usize;
        if len > self.buf.len() {
            return Err(eof_error());
        }
        let (bytes, rest) = self.buf.split_at(len);
        self.buf = rest;
        Ok(bytes)
    }

    fn read_i8(&mut self) -> WireResult<i8> {
        Ok(self.read_byte()? as _)
    }

    fn read_i16(&mut self) -> WireResult<i16> {
        Ok(self.read_zig_zag()? as _)
    }

    pub(super) fn read_i32(&mut self) -> WireResult<i32> {
        Ok(self.read_zig_zag()? as _)
    }

    pub(super) fn read_i64(&mut self) -> WireResult<i64> {
        self.read_zig_zag()
    }

    fn read_double(&mut self) -> WireResult<f64> {
        let bytes = self.buf.get(..8).ok_or_else(eof_error)?;
        let slice: [u8; 8] = bytes.try_into().unwrap();
        self.buf = &self.buf[8..];
        Ok(f64::from_le_bytes(slice))
    }

    #[inline]
    fn read_byte(&mut self) -> WireResult<u8> {
        let ret = *self.buf.first().ok_or_else(eof_error)?;
        self.buf = &self.buf[1..];
        Ok(ret)
    }
}

fn collection_u8_to_type(b: u8) -> WireResult<TType> {
    match b {
        0x01 | 0x02 => Ok(TType::Bool),
        o => u8_to_type(o),
    }
}

fn u8_to_type(b: u8) -> WireResult<TType> {
    match b {
        0x00 => Ok(TType::Stop),
        0x03 => Ok(TType::I08),
        0x04 => Ok(TType::I16),
        0x05 => Ok(TType::I32),
        0x06 => Ok(TType::I64),
        0x07 => Ok(TType::Double),
        0x08 => Ok(TType::String),
        0x09 => Ok(TType::List),
        0x0A => Ok(TType::Set),
        0x0B => Ok(TType::Map),
        0x0C => Ok(TType::Struct),
        _ => Err(INVALID),
    }
}

fn eof_error() -> WireError {
    WireError {
        kind: ErrorKind::EndOfFile,
    }
}
