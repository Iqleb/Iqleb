use super::protocol::{
    skip_value, ErrorKind, SliceProtocol, TType, WireError, WireResult, INVALID, MAX_SKIP_DEPTH,
};

#[derive(Clone, Copy)]
enum Idl {
    Wire(TType),
    WireOrList(TType),
    Struct(&'static [IdlField]),
    List(&'static [IdlField]),
    ListWire(TType),
    Encryption,
}

#[derive(Clone, Copy)]
struct IdlField {
    id: i16,
    idl: Idl,
}

const fn f(id: i16, idl: Idl) -> IdlField {
    IdlField { id, idl }
}

const STR: Idl = Idl::Wire(TType::String);
const I08: Idl = Idl::Wire(TType::I08);
const I16: Idl = Idl::Wire(TType::I16);
const I32: Idl = Idl::Wire(TType::I32);
const I64: Idl = Idl::Wire(TType::I64);
const BOOL: Idl = Idl::Wire(TType::Bool);

const TYPE_DEFINED_ORDER: &[IdlField] = &[];
const COLUMN_ORDER: &[IdlField] = &[f(1, Idl::Struct(TYPE_DEFINED_ORDER))];
const KEY_VALUE: &[IdlField] = &[f(1, STR), f(2, STR)];
const SORTING_COLUMN: &[IdlField] = &[f(1, I32), f(2, BOOL), f(3, BOOL)];
const STATISTICS: &[IdlField] = &[
    f(1, STR),
    f(2, STR),
    f(3, I64),
    f(4, I64),
    f(5, STR),
    f(6, STR),
    f(7, BOOL),
    f(8, BOOL),
];
const PAGE_ENCODING_STATS: &[IdlField] = &[f(1, I32), f(2, I32), f(3, I32)];
const SIZE_STATISTICS: &[IdlField] = &[
    f(1, I64),
    f(2, Idl::ListWire(TType::I64)),
    f(3, Idl::ListWire(TType::I64)),
];
const TIME_UNIT: &[IdlField] = &[
    f(1, Idl::Struct(&[])),
    f(2, Idl::Struct(&[])),
    f(3, Idl::Struct(&[])),
];
const LOGICAL_TYPE: &[IdlField] = &[
    f(1, Idl::Struct(&[])),
    f(2, Idl::Struct(&[])),
    f(3, Idl::Struct(&[])),
    f(4, Idl::Struct(&[])),
    f(5, Idl::Struct(DECIMAL_TYPE)),
    f(6, Idl::Struct(&[])),
    f(7, Idl::Struct(TIME_TYPE)),
    f(8, Idl::Struct(TIMESTAMP_TYPE)),
    f(10, Idl::Struct(INT_TYPE)),
    f(11, Idl::Struct(&[])),
    f(12, Idl::Struct(&[])),
    f(13, Idl::Struct(&[])),
    f(14, Idl::Struct(&[])),
    f(15, Idl::Struct(&[])),
    f(16, Idl::Struct(&[f(1, I08)])),
    f(17, Idl::Struct(&[f(1, STR)])),
    f(18, Idl::Struct(&[f(1, STR), f(2, I32)])),
];
const DECIMAL_TYPE: &[IdlField] = &[f(1, I32), f(2, I32)];
const INT_TYPE: &[IdlField] = &[f(1, I08), f(2, BOOL)];
const TIME_TYPE: &[IdlField] = &[f(1, BOOL), f(2, Idl::Struct(TIME_UNIT))];
const TIMESTAMP_TYPE: &[IdlField] = &[f(1, BOOL), f(2, Idl::Struct(TIME_UNIT))];
const SCHEMA_ELEMENT: &[IdlField] = &[
    f(1, I32),
    f(2, I32),
    f(3, I32),
    f(4, STR),
    f(5, I32),
    f(6, I32),
    f(7, I32),
    f(8, I32),
    f(9, I32),
    f(10, Idl::Struct(LOGICAL_TYPE)),
];
const COLUMN_META_DATA: &[IdlField] = &[
    f(1, I32),
    f(2, Idl::ListWire(TType::I32)),
    f(3, Idl::ListWire(TType::String)),
    f(4, I32),
    f(5, I64),
    f(6, I64),
    f(7, I64),
    f(8, Idl::List(KEY_VALUE)),
    f(9, I64),
    f(10, I64),
    f(11, I64),
    f(12, Idl::Struct(STATISTICS)),
    f(13, Idl::List(PAGE_ENCODING_STATS)),
    f(14, I64),
    f(15, Idl::WireOrList(TType::I32)),
    f(16, Idl::Struct(SIZE_STATISTICS)),
];
const COLUMN_CHUNK: &[IdlField] = &[
    f(1, STR),
    f(2, I64),
    f(3, Idl::Struct(COLUMN_META_DATA)),
    f(4, I64),
    f(5, I32),
    f(6, I64),
    f(7, I32),
    f(8, Idl::Encryption),
    f(9, STR),
];
const ROW_GROUP: &[IdlField] = &[
    f(1, Idl::List(COLUMN_CHUNK)),
    f(2, I64),
    f(3, I64),
    f(4, Idl::List(SORTING_COLUMN)),
    f(5, I64),
    f(6, I64),
    f(7, I16),
];
const FILE_META_DATA: &[IdlField] = &[
    f(1, I32),
    f(2, Idl::List(SCHEMA_ELEMENT)),
    f(3, I64),
    f(4, Idl::List(ROW_GROUP)),
    f(5, Idl::List(KEY_VALUE)),
    f(6, STR),
    f(7, Idl::List(COLUMN_ORDER)),
    f(8, Idl::Encryption),
];

fn walk_idl_struct(
    protocol: &mut SliceProtocol<'_>,
    fields: &[IdlField],
    depth: u8,
) -> WireResult<()> {
    if depth == 0 {
        return Err(WireError {
            kind: ErrorKind::DepthLimit,
        });
    }
    protocol.read_struct_begin();
    loop {
        let (wire, id) = protocol.read_field_begin()?;
        if wire == TType::Stop {
            break;
        }
        let Some(field) = fields.iter().find(|f| f.id == id) else {
            skip_value(protocol, wire, depth - 1)?;
            continue;
        };
        let expected = match field.idl {
            Idl::WireOrList(_) if wire == TType::List && protocol.tolerant => TType::List,
            Idl::Wire(t) | Idl::WireOrList(t) => t,
            Idl::Struct(_) | Idl::Encryption => TType::Struct,
            Idl::List(_) | Idl::ListWire(_) => TType::List,
        };
        if wire != expected {
            return Err(INVALID);
        }
        match field.idl {
            Idl::Wire(_) | Idl::WireOrList(_) => skip_value(protocol, wire, depth - 1)?,
            Idl::Encryption => {
                protocol.encrypted = true;
                skip_value(protocol, wire, depth - 1)?;
            }
            Idl::Struct(children) => walk_idl_struct(protocol, children, depth - 1)?,
            Idl::List(children) => {
                let (element_wire, count) = protocol.read_list_set_begin()?;
                if count > 0 && element_wire != TType::Struct {
                    return Err(INVALID);
                }
                for _ in 0..count {
                    walk_idl_struct(protocol, children, depth - 1)?;
                }
            }
            Idl::ListWire(wire_type) => {
                let (element_wire, count) = protocol.read_list_set_begin()?;
                if count > 0 && element_wire != wire_type {
                    return Err(INVALID);
                }
                for _ in 0..count {
                    skip_value(protocol, element_wire, depth - 1)?;
                }
            }
        }
    }
    protocol.read_struct_end();
    Ok(())
}

pub(super) fn walk_metadata_region(metadata: &[u8], tolerant: bool) -> WireResult<bool> {
    let mut protocol = SliceProtocol::new(metadata);
    protocol.tolerant = tolerant;
    let walked = walk_idl_struct(&mut protocol, FILE_META_DATA, MAX_SKIP_DEPTH);
    if protocol.encrypted {
        return Ok(true);
    }
    walked?;
    if !protocol.buf.is_empty() {
        return Err(INVALID);
    }
    Ok(false)
}
