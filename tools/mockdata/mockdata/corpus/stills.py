from __future__ import annotations

import struct
import zlib
from typing import Iterator

from . import FAMILIES, Member, derive

KINDS = ("png", "jpeg", "bmp", "webp", "apng")
PNG_MODES = (
    (1, 0), (2, 0), (4, 0), (8, 0), (16, 0), (8, 2), (16, 2), (1, 3), (2, 3), (4, 3), (8, 3),
    (8, 4), (16, 4), (8, 6), (16, 6),
)
APNG_MODES = ((8, 0), (8, 2), (8, 3), (8, 4), (8, 6), (16, 0), (16, 2), (16, 4), (16, 6))
CHANNELS = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}
ADAM7 = ((0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2))
SIGNATURE = b"\x89PNG\r\n\x1a\n"
MAX_SIDE = 160


def png_chunk(kind: bytes, data: bytes) -> bytes:
    body = kind + data
    return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))


def pixel_rows(rng, count: int, length: int) -> list[bytes]:
    style = rng.randrange(3)
    if style == 0:
        return [rng.randbytes(length) for _ in range(count)]
    if style == 1:
        row = rng.randbytes(length)
        return [row] * count
    return [bytes((x * 7 + y * 3) & 0xFF for x in range(length)) for y in range(count)]


def scanlines(rng, width: int, height: int, depth: int, colour: int) -> bytes:
    length = (width * CHANNELS[colour] * depth + 7) // 8
    filtered = rng.randrange(2) == 1
    out = bytearray()
    previous = bytes(length)
    for row in pixel_rows(rng, height, length):
        if filtered:
            out.append(2)
            out.extend((a - b) & 0xFF for a, b in zip(row, previous))
        else:
            out.append(0)
            out.extend(row)
        previous = row
    return bytes(out)


def interlaced(rng, width: int, height: int, depth: int, colour: int) -> bytes:
    out = bytearray()
    for x0, y0, dx, dy in ADAM7:
        pass_width = (width - x0 + dx - 1) // dx
        pass_height = (height - y0 + dy - 1) // dy
        if pass_width > 0 and pass_height > 0:
            out.extend(scanlines(rng, pass_width, pass_height, depth, colour))
    return bytes(out)


def palette(rng, depth: int) -> bytes:
    return rng.randbytes(3 * (1 << depth if depth < 8 else 256))


def side_chunks(rng, colour: int, depth: int) -> bytes:
    extra = b""
    if rng.random() < 0.3:
        extra += png_chunk(b"gAMA", struct.pack(">I", 45455))
    if rng.random() < 0.3:
        extra += png_chunk(b"pHYs", struct.pack(">IIB", 2835, 2835, 1))
    if colour == 3 and rng.random() < 0.5:
        extra += png_chunk(b"tRNS", bytes([rng.randrange(256) for _ in range(1 << min(depth, 4))]))
    return extra


def png(rng) -> bytes:
    depth, colour = PNG_MODES[rng.randrange(len(PNG_MODES))]
    width, height = rng.randrange(1, MAX_SIDE), rng.randrange(1, MAX_SIDE)
    adam = rng.random() < 0.3
    header = struct.pack(">IIBBBBB", width, height, depth, colour, 0, 0, int(adam))
    raw = interlaced(rng, width, height, depth, colour) if adam else scanlines(rng, width, height, depth, colour)
    parts = [SIGNATURE, png_chunk(b"IHDR", header), side_chunks(rng, colour, depth)]
    if colour == 3:
        parts.append(png_chunk(b"PLTE", palette(rng, depth)))
    parts.append(png_chunk(b"IDAT", zlib.compress(raw, 0)))
    parts.append(png_chunk(b"IEND", b""))
    return b"".join(parts)


def apng(rng) -> bytes:
    depth, colour = APNG_MODES[rng.randrange(len(APNG_MODES))]
    width, height = rng.randrange(2, MAX_SIDE), rng.randrange(2, MAX_SIDE)
    frames = rng.randrange(2, 5)
    hidden = rng.random() < 0.25
    parts = [SIGNATURE, png_chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, depth, colour, 0, 0, 0))]
    if colour == 3:
        parts.append(png_chunk(b"PLTE", palette(rng, depth)))
    parts.append(png_chunk(b"acTL", struct.pack(">II", frames - int(hidden), 0)))
    sequence = 0
    for frame in range(frames):
        if frame == 0 and hidden:
            parts.append(png_chunk(b"IDAT", zlib.compress(scanlines(rng, width, height, depth, colour), 0)))
            continue
        first = frame == int(hidden)
        frame_width = width if first else rng.randrange(1, width + 1)
        frame_height = height if first else rng.randrange(1, height + 1)
        x = 0 if first else rng.randrange(0, width - frame_width + 1)
        y = 0 if first else rng.randrange(0, height - frame_height + 1)
        control = struct.pack(
            ">IIIIIHHBB", sequence, frame_width, frame_height, x, y, rng.randrange(1, 50), 100,
            0 if first else rng.randrange(3), rng.randrange(2),
        )
        sequence += 1
        parts.append(png_chunk(b"fcTL", control))
        data = zlib.compress(scanlines(rng, frame_width, frame_height, depth, colour), 0)
        if frame == 0:
            parts.append(png_chunk(b"IDAT", data))
        else:
            parts.append(png_chunk(b"fdAT", struct.pack(">I", sequence) + data))
            sequence += 1
    parts.append(png_chunk(b"IEND", b""))
    return b"".join(parts)


def bmp(rng) -> bytes:
    bits = rng.choice((1, 4, 8, 24, 32))
    width, height = rng.randrange(1, MAX_SIDE), rng.randrange(1, MAX_SIDE)
    colours = 1 << bits if bits <= 8 else 0
    table = rng.randbytes(4 * colours) if colours else b""
    stride = (width * bits + 31) // 32 * 4
    pixels = b"".join(rng.randbytes(stride) for _ in range(height))
    top_down = rng.random() < 0.3
    offset = 54 + len(table)
    header = struct.pack(
        "<IiiHHIIiiII", 40, width, -height if top_down else height, 1, bits, 0, len(pixels), 2835, 2835, colours, 0,
    )
    return b"BM" + struct.pack("<IHHI", offset + len(pixels), 0, 0, offset) + header + table + pixels


def segment(marker: int, data: bytes) -> bytes:
    return bytes([0xFF, marker]) + struct.pack(">H", len(data) + 2) + data


def pack(stream: str) -> bytes:
    stream += "1" * (-len(stream) % 8)
    out = bytearray()
    for start in range(0, len(stream), 8):
        byte = int(stream[start:start + 8], 2)
        out.append(byte)
        if byte == 0xFF:
            out.append(0)
    return bytes(out)


def jpeg(rng) -> bytes:
    width, height = rng.randrange(1, MAX_SIDE), rng.randrange(1, MAX_SIDE)
    components = rng.choice((1, 3))
    sampling = rng.choice((0x11, 0x22, 0x21, 0x12)) if components == 3 else 0x11
    quant = rng.randrange(1, 40)
    frame = bytes([8]) + struct.pack(">HH", height, width) + bytes([components])
    for ident in range(1, components + 1):
        frame += bytes([ident, sampling if ident == 1 else 0x11, 0])
    dc_codes = bytes([0, 0, 0, 12] + [0] * 12)
    dc_table = bytes([0x00]) + dc_codes + bytes(range(12))
    ac_table = bytes([0x10, 1] + [0] * 15 + [0])
    scan = bytes([components])
    for ident in range(1, components + 1):
        scan += bytes([ident, 0x00])
    scan += bytes([0, 63, 0])
    h_max, v_max = (sampling >> 4, sampling & 15) if components == 3 else (1, 1)
    mcus = ((width + 8 * h_max - 1) // (8 * h_max)) * ((height + 8 * v_max - 1) // (8 * v_max))
    blocks = mcus * (h_max * v_max + 2 * (components == 3))
    bits = []
    for _ in range(blocks):
        category = rng.randrange(0, 7)
        bits.append(format(category, "04b"))
        if category:
            bits.append(format(rng.randrange(1 << category), f"0{category}b"))
        bits.append("0")
    return b"".join([
        b"\xFF\xD8", segment(0xDB, bytes([0]) + bytes([quant] * 64)), segment(0xC0, frame),
        segment(0xC4, dc_table), segment(0xC4, ac_table), segment(0xDA, scan), pack("".join(bits)), b"\xFF\xD9",
    ])


class Bits:
    def __init__(self) -> None:
        self.bytes = bytearray()
        self.pending = 0
        self.count = 0

    def put(self, value: int, width: int) -> None:
        self.pending |= value << self.count
        self.count += width
        while self.count >= 8:
            self.bytes.append(self.pending & 0xFF)
            self.pending >>= 8
            self.count -= 8

    def finish(self) -> bytes:
        if self.count:
            self.bytes.append(self.pending & 0xFF)
        return bytes(self.bytes)


def webp_chunk(name: bytes, data: bytes) -> bytes:
    return name + struct.pack("<I", len(data)) + data + (b"\0" if len(data) % 2 else b"")


def webp(rng) -> bytes:
    width, height = rng.randrange(1, MAX_SIDE), rng.randrange(1, MAX_SIDE)
    colour = [rng.randrange(256) for _ in range(4)]
    alpha = rng.random() < 0.4
    if not alpha:
        colour[3] = 255
    bits = Bits()
    bits.put(0x2F, 8)
    bits.put(width - 1, 14)
    bits.put(height - 1, 14)
    bits.put(int(alpha), 1)
    bits.put(0, 3)
    bits.put(0, 3)
    for symbol in (colour[1], colour[0], colour[2], colour[3], 0):
        bits.put(1, 1)
        bits.put(0, 1)
        bits.put(1, 1)
        bits.put(symbol, 8)
    body = webp_chunk(b"VP8L", bits.finish())
    if rng.random() < 0.5:
        flags = 0x10 if alpha else 0
        canvas = struct.pack("<I", flags)[:4] + (width - 1).to_bytes(3, "little") + (height - 1).to_bytes(3, "little")
        body = webp_chunk(b"VP8X", canvas) + body
    return b"RIFF" + struct.pack("<I", len(body) + 4) + b"WEBP" + body


BUILDERS = {"png": png, "jpeg": jpeg, "bmp": bmp, "webp": webp, "apng": apng}
EXTENSIONS = {"png": "png", "jpeg": "jpg", "bmp": "bmp", "webp": "webp", "apng": "png"}


@FAMILIES.register("stills")
def stills(seed: int, count: int) -> Iterator[Member]:
    for index in range(count):
        kind = KINDS[index % len(KINDS)]
        rng = derive(seed, "images", index)
        yield f"image_{index:04d}_{kind}.{EXTENSIONS[kind]}", BUILDERS[kind](rng)
