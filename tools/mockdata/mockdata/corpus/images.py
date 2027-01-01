from __future__ import annotations

import struct
import zlib
from typing import Iterator

from . import FAMILIES, Member, derive
from .stills import CHANNELS, SIGNATURE, png_chunk

PNG_LAYOUTS = (
    (0, 1), (0, 2), (0, 4), (0, 8), (0, 16), (2, 8), (2, 16), (3, 1), (3, 2), (3, 4), (3, 8),
    (4, 8), (4, 16), (6, 8), (6, 16),
)
TIFF_LAYOUTS = ((1, 1, 8), (1, 1, 16), (2, 3, 8), (2, 3, 16), (2, 4, 8))
SIDES = (1, 2, 3, 7, 16, 33, 64, 100, 257)
MODES = ("noise", "gradient", "flat")
KINDS = (
    [("png", layout) for layout in PNG_LAYOUTS]
    + [("bmp", bits) for bits in (8, 24, 32)]
    + [("gif", frames) for frames in (1, 3)]
    + [("tiff", layout) for layout in TIFF_LAYOUTS]
)


def samples(rng, mode: str, count: int, top: int) -> list[int]:
    if mode == "noise":
        return [rng.randint(0, top) for _ in range(count)]
    if mode == "gradient":
        return [(index * 7 + rng.randint(0, 3)) % (top + 1) for index in range(count)]
    return [top // 3] * count


def packed(values: list[int], depth: int) -> bytes:
    if depth == 16:
        return b"".join(struct.pack(">H", value) for value in values)
    if depth == 8:
        return bytes(values)
    out = bytearray()
    per_byte = 8 // depth
    for start in range(0, len(values), per_byte):
        byte = 0
        for value in values[start : start + per_byte] + [0] * (per_byte - len(values[start : start + per_byte])):
            byte = (byte << depth) | value
        out.append(byte)
    return bytes(out)


def png(rng, width: int, height: int, colour_type: int, depth: int, mode: str) -> bytes:
    per_row = width * CHANNELS[colour_type]
    top = (1 << depth) - 1
    rows = b"".join(b"\0" + packed(samples(rng, mode, per_row, top), depth) for _ in range(height))
    header = struct.pack(">IIBBBBB", width, height, depth, colour_type, 0, 0, 0)
    palette = b""
    if colour_type == 3:
        entries = [bytes(rng.randint(0, 255) for _ in range(3)) for _ in range(1 << depth)]
        palette = png_chunk(b"PLTE", b"".join(entries))
    return (
        SIGNATURE
        + png_chunk(b"IHDR", header)
        + palette
        + png_chunk(b"IDAT", zlib.compress(rows))
        + png_chunk(b"IEND", b"")
    )


def bmp(rng, width: int, height: int, bits: int, mode: str) -> bytes:
    pixel_bytes = bits // 8
    stride = (width * pixel_bytes + 3) // 4 * 4
    palette = b"".join(bytes([i, 255 - i, (i * 3) % 256, 0]) for i in range(256)) if bits == 8 else b""
    pixels = b"".join(
        bytes(samples(rng, mode, width * pixel_bytes, 255)) + bytes(stride - width * pixel_bytes)
        for _ in range(height)
    )
    offset = 14 + 40 + len(palette)
    info = struct.pack("<IiiHHIIiiII", 40, width, height, 1, bits, 0, len(pixels), 2835, 2835, 256 if bits == 8 else 0, 0)
    return b"BM" + struct.pack("<IHHI", offset + len(pixels), 0, 0, offset) + info + palette + pixels


def lzw(indices: bytes, minimum: int) -> bytes:
    clear, end = 1 << minimum, (1 << minimum) + 1
    width, burst = minimum + 1, (1 << minimum) - 2
    bits = bytearray()
    pending = count = 0

    def put(code: int) -> None:
        nonlocal pending, count
        pending |= code << count
        count += width
        while count >= 8:
            bits.append(pending & 255)
            pending >>= 8
            count -= 8

    put(clear)
    for position, index in enumerate(indices):
        if position and position % burst == 0:
            put(clear)
        put(index)
    put(end)
    if count:
        bits.append(pending & 255)
    out = bytearray([minimum])
    for start in range(0, len(bits), 255):
        block = bits[start : start + 255]
        out += bytes([len(block)]) + block
    return bytes(out) + b"\0"


def gif(rng, width: int, height: int, frames: int, mode: str) -> bytes:
    colours = 1 << rng.randint(1, 4)
    minimum = max(2, colours.bit_length() - 1)
    table = b"".join(bytes(rng.randint(0, 255) for _ in range(3)) for _ in range(colours))
    out = b"GIF89a" + struct.pack("<HHBBB", width, height, 0x80 | (colours.bit_length() - 2), 0, 0) + table
    if frames > 1:
        out += b"\x21\xff\x0bNETSCAPE2.0\x03\x01\0\0\0"
    for _ in range(frames):
        out += b"\x21\xf9\x04\x00" + struct.pack("<H", 5) + b"\0\0"
        out += b"\x2c" + struct.pack("<HHHHB", 0, 0, width, height, 0)
        out += lzw(bytes(samples(rng, mode, width * height, colours - 1)), minimum)
    return out + b"\x3b"


def tiff(rng, width: int, height: int, photometric: int, channels: int, depth: int, mode: str) -> bytes:
    values = samples(rng, mode, width * height * channels, (1 << depth) - 1)
    pixels = b"".join(struct.pack("<H", value) for value in values) if depth == 16 else bytes(values)
    tags = [
        (256, 4, 1, width), (257, 4, 1, height), (258, 3, channels, None), (259, 3, 1, 1),
        (262, 3, 1, photometric), (273, 4, 1, None), (277, 3, 1, channels), (278, 4, 1, height),
        (279, 4, 1, len(pixels)),
    ]
    if channels == 4:
        tags.append((338, 3, 1, 2))
    tags.sort()
    ifd_size = 2 + 12 * len(tags) + 4
    depths_at = 8 + ifd_size
    data_at = depths_at + (2 * channels if channels > 1 else 0)
    out = b"II*\0" + struct.pack("<I", 8) + struct.pack("<H", len(tags))
    for tag, kind, count, value in tags:
        if tag == 258:
            value = depths_at if channels > 1 else depth
        if tag == 273:
            value = data_at
        out += struct.pack("<HHI", tag, kind, count) + (struct.pack("<HH", value, 0) if kind == 3 and tag != 258 or (tag == 258 and channels == 1) else struct.pack("<I", value))
    out += struct.pack("<I", 0)
    if channels > 1:
        out += struct.pack("<H", depth) * channels
    return out + pixels


def member(rng, index: int) -> Member:
    kind, detail = KINDS[index % len(KINDS)]
    width, height = rng.choice(SIDES), rng.choice(SIDES)
    mode = rng.choice(MODES)
    if kind == "png":
        colour_type, depth = detail
        return f"png_c{colour_type}_d{depth}_{width}x{height}_{index}.png", png(rng, width, height, colour_type, depth, mode)
    if kind == "bmp":
        return f"bmp_b{detail}_{width}x{height}_{index}.bmp", bmp(rng, width, height, detail, mode)
    if kind == "gif":
        return f"gif_f{detail}_{width}x{height}_{index}.gif", gif(rng, width, height, detail, mode)
    photometric, channels, depth = detail
    return f"tiff_s{channels}_d{depth}_{width}x{height}_{index}.tif", tiff(rng, width, height, photometric, channels, depth, mode)


@FAMILIES.register("images")
def images(seed: int, count: int) -> Iterator[Member]:
    for index in range(count):
        yield member(derive(seed, "images", index), index)
