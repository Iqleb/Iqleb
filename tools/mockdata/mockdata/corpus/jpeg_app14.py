from __future__ import annotations

import struct
from typing import Iterator

from . import FAMILIES, Member, derive
from .stills import pack, segment

LAYOUTS = (
    ("grey", ((1,), (0,), (7,))),
    ("three", ((1, 2, 3), (0, 1, 2), (82, 71, 66))),
    ("four", ((1, 2, 3, 4), (0, 1, 2, 3), (67, 77, 89, 75))),
)
ADOBE = (None, 0, 1, 2, 3, 255)
JFIF = (True, False)
MODES = ("baseline", "progressive")
MAX_SIDE = 48
JFIF_SEGMENT = segment(0xE0, b"JFIF\0" + bytes([1, 1, 0]) + struct.pack(">HH", 1, 1) + bytes([0, 0]))


def cases() -> list[tuple[str, int, int | None, bool, str]]:
    return [
        (layout, ids, adobe, jfif, mode)
        for layout, variants in LAYOUTS
        for ids in range(len(variants))
        for adobe in ADOBE
        for jfif in JFIF
        for mode in MODES
    ]


def adobe_segment(transform: int) -> bytes:
    return segment(0xEE, b"Adobe" + struct.pack(">HHHB", 100, 0, 0, transform))


def ceil_div(value: int, divisor: int) -> int:
    return -(-value // divisor)


def entropy(rng, order: list[int], components: int, quant: int, ac_end: str) -> bytes:
    low, high = -1024 // quant, 1016 // quant
    previous = [0] * components
    bits = []
    for component in order:
        level = rng.randrange(low, high + 1)
        difference, previous[component] = level - previous[component], level
        category = abs(difference).bit_length()
        bits.append(format(category, "04b"))
        if category:
            bits.append(format(difference if difference > 0 else difference + (1 << category) - 1, f"0{category}b"))
        bits.append(ac_end)
    return pack("".join(bits))


def ac_scans(ids, sizes) -> bytes:
    out = b""
    for ident, (across, down) in zip(ids, sizes):
        out += segment(0xDA, bytes([1, ident, 0x00, 1, 63, 0])) + pack("0" * (across * down))
    return out


def build(rng, ids: tuple[int, ...], adobe: int | None, jfif: bool, mode: str) -> bytes:
    width, height = rng.randrange(1, MAX_SIDE), rng.randrange(1, MAX_SIDE)
    count = len(ids)
    sampling = rng.choice((0x11, 0x22)) if count == 3 else 0x11
    h_max, v_max = sampling >> 4, sampling & 15
    frame = bytes([8]) + struct.pack(">HH", height, width) + bytes([count])
    for index, ident in enumerate(ids):
        frame += bytes([ident, sampling if index == 0 else 0x11, 0])
    dc_table = bytes([0x00, 0, 0, 0, 12] + [0] * 12 + list(range(12)))
    ac_table = bytes([0x10, 1] + [0] * 15 + [0])
    scan = bytes([count])
    for ident in ids:
        scan += bytes([ident, 0x00])
    scan += bytes([0, 0, 0]) if mode == "progressive" else bytes([0, 63, 0])
    mcus = ((width + 8 * h_max - 1) // (8 * h_max)) * ((height + 8 * v_max - 1) // (8 * v_max))
    order = ([0] * (h_max * v_max) + list(range(1, count))) * mcus
    quant = rng.randrange(1, 30)
    tables = segment(0xC4, dc_table) + segment(0xC4, ac_table)
    sizes = []
    for index in range(count):
        h, v = (h_max, v_max) if index == 0 else (1, 1)
        sizes.append((ceil_div(ceil_div(width * h, h_max), 8), ceil_div(ceil_div(height * v, v_max), 8)))
    tail = ac_scans(ids, sizes) if mode == "progressive" else b""
    markers = (JFIF_SEGMENT if jfif else b"") + (b"" if adobe is None else adobe_segment(adobe))
    return b"".join([
        b"\xFF\xD8", markers, segment(0xDB, bytes([0]) + bytes([quant] * 64)),
        segment(0xC2 if mode == "progressive" else 0xC0, frame), tables, segment(0xDA, scan),
        entropy(rng, order, count, quant, "" if mode == "progressive" else "0"), tail, b"\xFF\xD9",
    ])


@FAMILIES.register("jpeg_app14")
def jpeg_app14(seed: int, count: int) -> Iterator[Member]:
    table = cases()
    variants = dict(LAYOUTS)
    for index in range(count):
        layout, variant, adobe, jfif, mode = table[index % len(table)]
        rng = derive(seed, "jpeg_app14", index)
        tag = "none" if adobe is None else str(adobe)
        name = f"jpeg_{index:04d}_{layout}_ids{variant}_adobe{tag}_{'jfif' if jfif else 'nojfif'}_{mode}.jpg"
        yield name, build(rng, variants[layout][variant], adobe, jfif, mode)
