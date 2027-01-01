from __future__ import annotations

from typing import Callable

BYTE_ARRAY = 6
COLUMN_TYPE, COLUMN_STATISTICS = 1, 12
FOOTER_ROW_GROUPS, ROW_GROUP_COLUMNS, CHUNK_METADATA = 4, 1, 3
STATISTICS_FLAGS = (7, 8)
TRUE, FALSE = 1, 2
LIST, SET, MAP, STRUCT = 9, 10, 11, 12
Fields = list[list]


def zigzag(value: int) -> int:
    return (value << 1) ^ (value >> 63)


def unzigzag(value: int) -> int:
    return (value >> 1) ^ -(value & 1)


def put_varint(out: bytearray, value: int) -> None:
    while value > 0x7F:
        out.append(value & 0x7F | 0x80)
        value >>= 7
    out.append(value)


def get_varint(data: bytes, at: int) -> tuple[int, int]:
    value = shift = 0
    while True:
        byte = data[at]
        at += 1
        value |= (byte & 0x7F) << shift
        if byte < 0x80:
            return value, at
        shift += 7


def get_value(data: bytes, at: int, kind: int):
    if kind in (TRUE, FALSE):
        return None, at
    if kind == 3:
        return data[at], at + 1
    if kind in (4, 5, 6):
        raw, at = get_varint(data, at)
        return unzigzag(raw), at
    if kind == 7:
        return data[at : at + 8], at + 8
    if kind == 8:
        size, at = get_varint(data, at)
        return data[at : at + size], at + size
    if kind in (LIST, SET):
        header = data[at]
        size, at = header >> 4, at + 1
        if size == 15:
            size, at = get_varint(data, at)
        items = []
        for _ in range(size):
            item, at = get_value(data, at, header & 0x0F)
            items.append(item)
        return (header & 0x0F, items), at
    if kind == MAP:
        size, at = get_varint(data, at)
        if size == 0:
            return (0, 0, []), at
        types = data[at]
        at += 1
        pairs = []
        for _ in range(size):
            key, at = get_value(data, at, types >> 4)
            item, at = get_value(data, at, types & 0x0F)
            pairs.append((key, item))
        return (types >> 4, types & 0x0F, pairs), at
    return get_struct(data, at)


def get_struct(data: bytes, at: int) -> tuple[Fields, int]:
    fields, previous = [], 0
    while True:
        header = data[at]
        at += 1
        if header == 0:
            return fields, at
        kind = header & 0x0F
        if header >> 4:
            previous += header >> 4
        else:
            raw, at = get_varint(data, at)
            previous = unzigzag(raw)
        value, at = get_value(data, at, kind)
        fields.append([previous, kind, value])


def put_value(out: bytearray, kind: int, value) -> None:
    if kind in (TRUE, FALSE):
        return
    if kind == 3:
        out.append(value)
    elif kind in (4, 5, 6):
        put_varint(out, zigzag(value))
    elif kind == 7:
        out += value
    elif kind == 8:
        put_varint(out, len(value))
        out += value
    elif kind in (LIST, SET):
        item_kind, items = value
        if len(items) < 15:
            out.append(len(items) << 4 | item_kind)
        else:
            out.append(0xF0 | item_kind)
            put_varint(out, len(items))
        for item in items:
            put_value(out, item_kind, item)
    elif kind == MAP:
        key_kind, item_kind, pairs = value
        put_varint(out, len(pairs))
        if pairs:
            out.append(key_kind << 4 | item_kind)
            for key, item in pairs:
                put_value(out, key_kind, key)
                put_value(out, item_kind, item)
    else:
        put_struct(out, value)


def put_struct(out: bytearray, fields: Fields) -> None:
    previous = 0
    for field_id, kind, value in fields:
        delta = field_id - previous
        if 0 < delta <= 15:
            out.append(delta << 4 | kind)
        else:
            out.append(kind)
            put_varint(out, zigzag(field_id))
        put_value(out, kind, value)
        previous = field_id
    out.append(0)


def field(fields: Fields, field_id: int) -> list | None:
    return next((entry for entry in fields if entry[0] == field_id), None)


def clear_flags(statistics: Fields) -> None:
    statistics[:] = [entry for entry in statistics if entry[0] not in STATISTICS_FLAGS]


def truncate_bounds(statistics: Fields, width: int) -> None:
    for entry in statistics:
        if entry[0] in (1, 5) and len(entry[2]) > width:
            head = bytearray(entry[2][:width])
            head[-1] = min(head[-1] + 1, 0xFF)
            entry[2] = bytes(head)
        elif entry[0] in (2, 6):
            entry[2] = entry[2][:width]
    clear_flags(statistics)


def rewrite_footer(data: bytes, edit: Callable[[Fields], None]) -> bytes:
    size = int.from_bytes(data[-8:-4], "little")
    start = len(data) - 8 - size
    footer, end = get_struct(data, start)
    if end != len(data) - 8:
        raise ValueError("footer is not one thrift struct")
    for group in (field(footer, FOOTER_ROW_GROUPS) or [0, 0, (0, [])])[2][1]:
        for chunk in field(group, ROW_GROUP_COLUMNS)[2][1]:
            metadata = field(chunk, CHUNK_METADATA)[2]
            statistics = field(metadata, COLUMN_STATISTICS)
            if statistics is not None and field(metadata, COLUMN_TYPE)[2] == BYTE_ARRAY:
                edit(statistics[2])
    out = bytearray()
    put_struct(out, footer)
    return data[:start] + bytes(out) + len(out).to_bytes(4, "little") + data[-4:]


def without_exact_flags(data: bytes) -> bytes:
    return rewrite_footer(data, clear_flags)


def with_truncated_bounds(data: bytes, width: int) -> bytes:
    return rewrite_footer(data, lambda statistics: truncate_bounds(statistics, width))
