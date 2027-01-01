use arrow::ipc::{Field as IpcField, MessageHeader, Schema as IpcSchema, Type};
use std::borrow::Cow;

const CONTINUATION: [u8; 4] = [0xff; 4];
const SLOT_ALIGN: usize = 8;
const VARIADIC_COUNTS: usize = 4;

fn u16_at(bytes: &[u8], at: usize) -> Option<usize> {
    let end = at.checked_add(2)?;
    Some(usize::from(u16::from_le_bytes(
        bytes.get(at..end)?.try_into().ok()?,
    )))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<usize> {
    let end = at.checked_add(4)?;
    usize::try_from(u32::from_le_bytes(bytes.get(at..end)?.try_into().ok()?)).ok()
}

fn follow(bytes: &[u8], at: usize) -> Option<usize> {
    at.checked_add(u32_at(bytes, at)?)
}

pub(super) fn field(bytes: &[u8], table: usize, index: usize) -> Option<usize> {
    let back = i32::from_le_bytes(bytes.get(table..table.checked_add(4)?)?.try_into().ok()?);
    let vtable = table.checked_add_signed(isize::try_from(-i64::from(back)).ok()?)?;
    let entry = 4 + 2 * index;
    if entry + 2 > u16_at(bytes, vtable)? {
        return None;
    }
    match u16_at(bytes, vtable.checked_add(entry)?)? {
        0 => None,
        offset => table.checked_add(offset),
    }
}

fn variadic_counts_slot(bytes: &[u8]) -> Option<(usize, bool)> {
    let message = follow(bytes, 0)?;
    let kind = *bytes.get(field(bytes, message, 1)?)?;
    let header = follow(bytes, field(bytes, message, 2)?)?;
    let (batch, record) = match kind {
        k if k == MessageHeader::RecordBatch.0 => (header, true),
        k if k == MessageHeader::DictionaryBatch.0 => {
            (follow(bytes, field(bytes, header, 1)?)?, false)
        }
        _ => return None,
    };
    Some((field(bytes, batch, VARIADIC_COUNTS)?, record))
}

fn collect_slots(field: IpcField<'_>, slots: &mut Vec<bool>) {
    if field.dictionary().is_some() {
        slots.push(true);
    } else if matches!(field.type_type(), Type::Utf8View | Type::BinaryView) {
        slots.push(false);
    } else {
        for child in field.children().into_iter().flatten() {
            collect_slots(child, slots);
        }
    }
}

pub(super) fn count_slots(schema: Option<IpcSchema<'_>>) -> Vec<bool> {
    let mut slots = Vec::new();
    for field in schema.and_then(|s| s.fields()).into_iter().flatten() {
        collect_slots(field, &mut slots);
    }
    slots
}

fn moved_counts(bytes: &[u8], slots: &[bool]) -> Option<Vec<u8>> {
    let (slot, record) = variadic_counts_slot(bytes)?;
    let vector = follow(bytes, slot)?;
    let count = u32_at(bytes, vector)?;
    let data = vector + 4;
    let values: Vec<&[u8; 8]> = bytes
        .get(data..)?
        .as_chunks::<8>()
        .0
        .iter()
        .take(count)
        .collect();
    if values.len() != count {
        return None;
    }
    let dropping = record && count == slots.len() && slots.contains(&true);
    if vector % SLOT_ALIGN == SLOT_ALIGN - 4 && !dropping {
        return None;
    }
    let kept: Vec<&[u8; 8]> = values
        .into_iter()
        .enumerate()
        .filter(|(index, _)| !(dropping && slots[*index]))
        .map(|(_, value)| value)
        .collect();
    let mut moved = bytes.to_vec();
    let padding = (2 * SLOT_ALIGN - 4 - moved.len() % SLOT_ALIGN) % SLOT_ALIGN;
    moved.extend_from_slice(&[0; SLOT_ALIGN][..padding]);
    let new_vector = moved.len();
    moved.extend_from_slice(&u32::try_from(kept.len()).ok()?.to_le_bytes());
    for value in kept {
        moved.extend_from_slice(value);
    }
    let relative = u32::try_from(new_vector - slot).ok()?;
    moved
        .get_mut(slot..slot + 4)?
        .copy_from_slice(&relative.to_le_bytes());
    Some(moved)
}

pub(super) fn flatbuffer<'a>(
    framed: &'a [u8],
    length: usize,
    slots: &[bool],
) -> Option<Cow<'a, [u8]>> {
    let framed = framed.get(..length)?;
    let skip = if framed.get(..4)? == CONTINUATION {
        8
    } else {
        4
    };
    let bytes = framed.get(skip..)?;
    Some(moved_counts(bytes, slots).map_or(Cow::Borrowed(bytes), Cow::Owned))
}
