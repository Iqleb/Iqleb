use super::protocol::{
    skip_value, struct_fields, SliceProtocol, TType, WireResult, MAX_SKIP_DEPTH,
};
use crate::nested::MAX_NESTED_DEPTH;

const MAX_GROUP_DEPTH: usize = 2 * MAX_NESTED_DEPTH as usize;
const FILE_SCHEMA_FIELD: i16 = 2;
const FILE_ROWS_FIELD: i16 = 3;
const FILE_ROW_GROUPS_FIELD: i16 = 4;
const GROUP_ROWS_FIELD: i16 = 3;
const ELEMENT_NAME_FIELD: i16 = 4;
const ELEMENT_CHILDREN_FIELD: i16 = 5;

pub(super) enum SchemaFault {
    TooDeep { column: String },
    Inconsistent,
}

#[derive(Default)]
pub(super) struct SchemaShape {
    pub(super) fault: Option<SchemaFault>,
    pub(super) leaves: u64,
    pub(super) groups: u64,
    pub(super) rows: i64,
    pub(super) row_groups: u64,
    pub(super) name_bytes: u64,
}

struct Element<'a> {
    name: &'a [u8],
    children: i32,
}

fn read_element<'a>(protocol: &mut SliceProtocol<'a>) -> WireResult<Element<'a>> {
    let mut element = Element {
        name: &[],
        children: 0,
    };
    protocol.read_struct_begin();
    loop {
        let (wire, id) = protocol.read_field_begin()?;
        if wire == TType::Stop {
            break;
        }
        match (id, wire) {
            (ELEMENT_NAME_FIELD, TType::String) => element.name = protocol.read_bytes()?,
            (ELEMENT_CHILDREN_FIELD, TType::I32) => element.children = protocol.read_i32()?,
            _ => skip_value(protocol, wire, MAX_SKIP_DEPTH)?,
        }
    }
    protocol.read_struct_end();
    Ok(element)
}

pub(super) fn schema_shape(metadata: &[u8]) -> WireResult<SchemaShape> {
    let mut protocol = SliceProtocol::new(metadata);
    let mut shape = SchemaShape::default();
    let mut schema_seen = false;
    let mut rows_seen = false;
    let mut row_groups_seen = false;
    let mut group_rows = 0i64;
    protocol.read_struct_begin();
    loop {
        let (wire, id) = protocol.read_field_begin()?;
        if wire == TType::Stop {
            break;
        }
        match (id, wire) {
            (FILE_SCHEMA_FIELD, _) if !schema_seen => {
                shape.fault = scan_schema(&mut protocol, &mut shape)?;
                if shape.fault.is_some() {
                    return Ok(shape);
                }
                schema_seen = true;
            }
            (FILE_ROWS_FIELD, TType::I64) if !rows_seen => {
                shape.rows = protocol.read_i64()?;
                rows_seen = true;
            }
            (FILE_ROW_GROUPS_FIELD, _) if !row_groups_seen => {
                (group_rows, shape.row_groups) = scan_row_groups(&mut protocol)?;
                row_groups_seen = true;
            }
            _ => skip_value(&mut protocol, wire, MAX_SKIP_DEPTH)?,
        }
        if schema_seen && rows_seen && row_groups_seen {
            break;
        }
    }
    shape.rows = shape.rows.max(group_rows);
    Ok(shape)
}

fn scan_row_groups(protocol: &mut SliceProtocol) -> WireResult<(i64, u64)> {
    let (_, count) = protocol.read_list_set_begin()?;
    let mut rows = 0i64;
    for _ in 0..count {
        struct_fields(protocol, |protocol, wire, id| {
            if (id, wire) != (GROUP_ROWS_FIELD, TType::I64) {
                return Ok(None);
            }
            rows = rows.saturating_add(protocol.read_i64()?.max(0));
            Ok(Some(()))
        })?;
    }
    Ok((rows, u64::try_from(count).unwrap_or(0)))
}

fn scan_schema(
    protocol: &mut SliceProtocol,
    shape: &mut SchemaShape,
) -> WireResult<Option<SchemaFault>> {
    let (_, count) = protocol.read_list_set_begin()?;
    let mut pending: Vec<i32> = Vec::new();
    let mut column: &[u8] = &[];
    for remaining in (0..count).rev() {
        let element = read_element(protocol)?;
        while pending.last() == Some(&0) {
            pending.pop();
        }
        if pending.len() == 1 {
            column = element.name;
        }
        if let Some(last) = pending.last_mut() {
            *last -= 1;
        }
        if remaining + 1 < count {
            shape.name_bytes += element.name.len() as u64;
            if element.children > 0 {
                shape.groups += 1;
            } else {
                shape.leaves += 1;
            }
        }
        if element.children > 0 {
            pending.push(element.children);
            if pending.len() > MAX_GROUP_DEPTH + 1 {
                return Ok(Some(SchemaFault::TooDeep {
                    column: String::from_utf8_lossy(column).into_owned(),
                }));
            }
        }
        if element.children > remaining {
            return Ok(Some(SchemaFault::Inconsistent));
        }
    }
    Ok(None)
}
