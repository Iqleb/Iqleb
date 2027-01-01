from __future__ import annotations

import numpy as np
import pyarrow as pa
import pyarrow.parquet as pq

from . import Member, derive, per_index

ENCODINGS = {
    "dict": None,
    "plain": "PLAIN",
    "deltalen": "DELTA_LENGTH_BYTE_ARRAY",
    "deltabyte": "DELTA_BYTE_ARRAY",
}
CODECS = ("NONE", "SNAPPY", "ZSTD")
PAGE_VERSIONS = ("1.0", "2.0")
SHAPES = ("flat", "flat", "flat", "list")
KINDS = ("lone_continuation", "truncated", "split", "bad_lead", "none", "none")
ROW_COUNTS = (5, 9, 40, 300, 9000)
BATCH_ROW_COUNTS = (8192, 8193, 16385)
ROW_GROUPS = (7, 100, 8192, 20000, None)
LETTERS = "abcdefgh"
MULTIBYTE = ("é", "ß", "€", "語", "𝄞", "ж")
TRUNCATIONS = (b"\xe2\x82", b"\xf0\x9d\x84", b"\xc2")
CONTINUATIONS = (0x80, 0xA0, 0xBF)
BAD_LEADS = (0xC0, 0xC1, 0xF5, 0xFE, 0xFF)


def word(rng) -> bytes:
    letters = (rng.choice(LETTERS) if rng.random() < 0.8 else rng.choice(MULTIBYTE) for _ in range(rng.randint(1, 8)))
    return "".join(letters).encode()


def inject(rng, values: list[bytes], positions: list[int]) -> str:
    kind = rng.choice(KINDS)
    if kind == "none" or len(positions) < 3:
        return "none"
    at = rng.choice(positions[:-1] if kind == "split" else positions)
    if kind == "lone_continuation":
        values[at] = bytes([rng.choice(CONTINUATIONS)]) + values[at]
    elif kind == "truncated":
        values[at] += rng.choice(TRUNCATIONS)
    elif kind == "split":
        following = positions[positions.index(at) + 1]
        values[at] += b"\xe2\x82"
        values[following] = b"\xac" + values[following]
    else:
        values[at] += bytes([rng.choice(BAD_LEADS)]) + b"x"
    return kind


def invalid_alone(value: bytes) -> bool:
    try:
        value.decode()
    except UnicodeDecodeError:
        return True
    return False


def string_array(values: list[bytes], nulls: list[bool]) -> pa.Array:
    lengths = np.array([0 if null else len(value) for value, null in zip(values, nulls)], dtype=np.int32)
    offsets = np.concatenate([[0], np.cumsum(lengths)]).astype(np.int32)
    data = b"".join(b"" if null else value for value, null in zip(values, nulls))
    validity = None
    if any(nulls):
        bits = np.packbits(np.array([0 if null else 1 for null in nulls], dtype=np.uint8), bitorder="little")
        validity = pa.py_buffer(bits.tobytes())
    return pa.Array.from_buffers(pa.string(), len(values), [validity, pa.py_buffer(offsets.tobytes()), pa.py_buffer(data)])


def flat_column(rng, rows: int) -> tuple[pa.Array, str, int | None]:
    nullable = rng.random() < 0.4
    nulls = [nullable and rng.random() < 0.25 for _ in range(rows)]
    values = [word(rng) for _ in range(rows)]
    kind = inject(rng, values, [at for at in range(rows) if not nulls[at]])
    first = next((at + 1 for at in range(rows) if not nulls[at] and invalid_alone(values[at])), None)
    return string_array(values, nulls), kind, first


def list_column(rng, rows: int) -> tuple[pa.Array, str, int | None]:
    sizes = [rng.randint(0, 3) for _ in range(rows)]
    items = [word(rng) for _ in range(sum(sizes))]
    kind = inject(rng, items, list(range(len(items))))
    owner = np.repeat(np.arange(rows), sizes)
    bad = [at for at, item in enumerate(items) if invalid_alone(item)]
    first = int(owner[bad[0]]) + 1 if bad else None
    offsets = np.concatenate([[0], np.cumsum(sizes)]).astype(np.int32)
    column = pa.ListArray.from_arrays(pa.array(offsets, type=pa.int32()), string_array(items, [False] * len(items)))
    return column, kind, first


@per_index("parquet_text")
def parquet_text_file(seed: int, index: int) -> Member:
    rng = derive(seed, "parquet_text", index)
    shape = rng.choice(SHAPES)
    rows = rng.choice(BATCH_ROW_COUNTS if index % 7 == 0 else ROW_COUNTS)
    label = rng.choice(sorted(ENCODINGS))
    codec = rng.choice(CODECS)
    version = rng.choice(PAGE_VERSIONS)
    group = rng.choice(ROW_GROUPS) or rows
    column, kind, first = (flat_column if shape == "flat" else list_column)(rng, rows)
    options = {"compression": codec, "data_page_version": version, "row_group_size": group, "write_statistics": False}
    encoding = ENCODINGS[label]
    if encoding is None:
        options["use_dictionary"] = True
    else:
        path = "t" if shape == "flat" else "t.list.element"
        options.update(use_dictionary=False, column_encoding={path: encoding})
    sink = pa.BufferOutputStream()
    pq.write_table(pa.table({"t": column}), sink, **options)
    expected = f"r{first}" if first else "ok"
    return f"text_{index:04d}_{shape}_{kind}_{label}_{expected}.parquet", sink.getvalue().to_pybytes()
