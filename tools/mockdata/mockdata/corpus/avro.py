from __future__ import annotations

import json
import random
import struct
import zlib
from typing import Callable

from . import Member, derive, per_index

CODECS = ("null", "deflate", "snappy", "zstandard")
Encoder = Callable[[random.Random], bytes]
Typed = tuple[object, Encoder]


def varint(value: int) -> bytes:
    rest = (value << 1) ^ (value >> 63)
    out = bytearray()
    while rest >= 0x80:
        out.append(rest & 0x7F | 0x80)
        rest >>= 7
    out.append(rest)
    return bytes(out)


def blob(data: bytes) -> bytes:
    return varint(len(data)) + data


def crc32c(data: bytes) -> int:
    crc = 0xFFFFFFFF
    for byte in data:
        crc ^= byte
        for _ in range(8):
            crc = (crc >> 1) ^ (0x82F63B78 if crc & 1 else 0)
    return crc ^ 0xFFFFFFFF


def snappy_literals(data: bytes) -> bytes:
    out = bytearray()
    size = len(data)
    while True:
        out.append(size & 0x7F | (0x80 if size >= 0x80 else 0))
        size >>= 7
        if not size:
            break
    for start in range(0, len(data), 60):
        chunk = data[start : start + 60]
        out.append((len(chunk) - 1) << 2)
        out += chunk
    return bytes(out) + struct.pack(">I", crc32c(data))


def zstd_raw_frame(data: bytes) -> bytes:
    size = len(data)
    if size < 256:
        header = b"\x20" + bytes([size])
    else:
        header = b"\x60" + struct.pack("<H", size - 256)
    return b"\x28\xb5\x2f\xfd" + header + struct.pack("<I", size << 3 | 1)[:3] + data


def compress(codec: str, data: bytes) -> bytes:
    if codec == "deflate":
        engine = zlib.compressobj(6, zlib.DEFLATED, -15)
        return engine.compress(data) + engine.flush()
    if codec == "snappy":
        return snappy_literals(data)
    if codec == "zstandard":
        return zstd_raw_frame(data)
    return data


def text(rng: random.Random) -> str:
    return "".join(rng.choices("abcxyz é漢😀 ,\"", k=rng.randint(0, 8)))


class Builder:
    def __init__(self, rng: random.Random, reuse: float):
        self.rng = rng
        self.reuse = reuse
        self.named: list[tuple[str, Encoder]] = []
        self.defined = 0

    def leaf(self) -> Typed:
        rng = self.rng
        choices: list[Typed] = [
            ("null", lambda r: b""),
            ("boolean", lambda r: bytes([r.randint(0, 1)])),
            ("int", lambda r: varint(r.randint(-(2**31), 2**31 - 1))),
            ("long", lambda r: varint(r.randint(-(2**63), 2**63 - 1))),
            ("float", lambda r: struct.pack("<f", r.randint(-1000, 1000) / 8)),
            ("double", lambda r: struct.pack("<d", r.uniform(-1e6, 1e6))),
            ("bytes", lambda r: blob(r.randbytes(r.randint(0, 6)))),
            ("string", lambda r: blob(text(r).encode())),
            ({"type": "int", "logicalType": "date"}, lambda r: varint(r.randint(0, 30000))),
            ({"type": "int", "logicalType": "time-millis"}, lambda r: varint(r.randint(0, 86399999))),
            (
                {"type": "long", "logicalType": "timestamp-micros"},
                lambda r: varint(r.randint(0, 2 * 10**15)),
            ),
            (
                {"type": "long", "logicalType": "timestamp-millis"},
                lambda r: varint(r.randint(0, 2 * 10**12)),
            ),
            (
                {"type": "bytes", "logicalType": "decimal", "precision": 10, "scale": 2},
                lambda r: blob(r.randint(-(10**9), 10**9).to_bytes(5, "big", signed=True)),
            ),
            (
                {"type": "string", "logicalType": "uuid"},
                lambda r: blob(str(__import__("uuid").UUID(int=r.getrandbits(128))).encode()),
            ),
        ]
        return rng.choice(choices)

    def definition(self, depth: int) -> Typed:
        rng = self.rng
        name = f"N{self.defined}"
        self.defined += 1
        kind = rng.choice(("record", "record", "enum", "fixed"))
        if kind == "enum":
            symbols = [f"S{index}" for index in range(rng.randint(1, 5))]
            encoder = lambda r, n=len(symbols): varint(r.randrange(n))
            schema = {"type": "enum", "name": name, "symbols": symbols}
        elif kind == "fixed":
            size = rng.randint(1, 8)
            encoder = lambda r, n=size: r.randbytes(n)
            schema = {"type": "fixed", "name": name, "size": size}
        else:
            fields = [self.value(depth + 1) for _ in range(rng.randint(1, 4))]
            names = [f"f{index}" for index in range(len(fields))]
            encoder = lambda r, f=tuple(f[1] for f in fields): b"".join(e(r) for e in f)
            schema = {
                "type": "record",
                "name": name,
                "fields": [{"name": n, "type": f[0]} for n, f in zip(names, fields)],
            }
        self.named.append((name, encoder))
        return schema, encoder

    def value(self, depth: int) -> Typed:
        rng = self.rng
        if self.named and rng.random() < self.reuse:
            name, encoder = rng.choice(self.named)
            return name, encoder
        if depth >= 4:
            return self.leaf()
        shape = rng.choice(("leaf", "leaf", "array", "map", "nullable", "named", "union"))
        if shape == "leaf":
            return self.leaf()
        if shape == "named":
            return self.definition(depth)
        inner_schema, inner = self.value(depth + 1)
        if shape == "array":
            return {"type": "array", "items": inner_schema}, lambda r: self.collection(r, inner, False)
        if shape == "map":
            return {"type": "map", "values": inner_schema}, lambda r: self.collection(r, inner, True)
        if shape == "nullable":
            if isinstance(inner_schema, list) or inner_schema == "null":
                return inner_schema, inner
            return ["null", inner_schema], lambda r: (
                varint(0) if r.random() < 0.3 else varint(1) + inner(r)
            )
        other_schema, other = self.leaf()
        if self.base(inner_schema) == self.base(other_schema) or isinstance(inner_schema, list):
            return inner_schema, inner
        return [inner_schema, other_schema], lambda r: (
            varint(0) + inner(r) if r.random() < 0.5 else varint(1) + other(r)
        )

    @staticmethod
    def base(schema: object) -> str:
        return schema["type"] if isinstance(schema, dict) else str(schema)

    @staticmethod
    def collection(rng: random.Random, inner: Encoder, keyed: bool) -> bytes:
        out = bytearray()
        count = rng.randint(0, 3)
        if count:
            out += varint(count)
            for index in range(count):
                if keyed:
                    out += blob(f"k{index}".encode())
                out += inner(rng)
        return bytes(out) + varint(0)


@per_index("avro")
def avro_file(seed: int, index: int) -> Member:
    rng = derive(seed, "avro", index)
    builder = Builder(rng, rng.choice((0.0, 0.3, 0.7)))
    fields = [builder.value(1) for _ in range(rng.randint(1, 6))]
    schema = {
        "type": "record",
        "name": "Row",
        "fields": [{"name": f"c{position}", "type": field[0]} for position, field in enumerate(fields)],
    }
    encoders = [field[1] for field in fields]
    codec = CODECS[index % len(CODECS)]
    sync = rng.randbytes(16)
    header = b"Obj\x01"
    entries = [(b"avro.schema", json.dumps(schema).encode())]
    if codec != "null" or rng.random() < 0.5:
        entries.append((b"avro.codec", codec.encode()))
    header += varint(len(entries)) + b"".join(blob(k) + blob(v) for k, v in entries)
    header += varint(0) + sync
    body = bytearray()
    for _ in range(rng.choice((0, 1, 2, 3))):
        rows = rng.choice((0, 1, rng.randint(2, 12)))
        data = b"".join(encode(rng) for _ in range(rows) for encode in encoders)
        if len(data) > 60000:
            data, rows = b"", 0
        body += varint(rows) + blob(compress(codec, data)) + sync
    return f"avro_{index:04d}_{codec}.avro", header + bytes(body)
