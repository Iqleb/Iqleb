import os
import struct
import subprocess
import sys
import tempfile
import zlib

from PIL import Image

IQLEB = sys.argv[1] if len(sys.argv) > 1 else "target/debug/iqleb"
WIDTH, HEIGHT = 37, 23
COLOUR_TYPES = {"L": (0, 1), "LA": (4, 2), "RGB": (2, 3), "RGBA": (6, 4)}


def chunk(kind, data):
    body = kind + data
    return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))


def samples(channels, depth):
    top = (1 << depth) - 1
    return [
        [(x * 13 + y * 29 + c * 71 + 5) * (top // 255 or 1) % (top + 1) for c in range(channels)]
        for y in range(HEIGHT)
        for x in range(WIDTH)
    ]


def write_png(path, colour, depth, pixels):
    code, channels = COLOUR_TYPES[colour]
    fmt = ">H" if depth == 16 else ">B"
    rows = b""
    for y in range(HEIGHT):
        row = pixels[y * WIDTH:(y + 1) * WIDTH]
        rows += b"\0" + b"".join(struct.pack(fmt, s) for px in row for s in px)
    with open(path, "wb") as out:
        out.write(b"\x89PNG\r\n\x1a\n")
        out.write(chunk(b"IHDR", struct.pack(">IIBBBBB", WIDTH, HEIGHT, depth, code, 0, 0, 0)))
        out.write(chunk(b"IDAT", zlib.compress(rows)))
        out.write(chunk(b"IEND", b""))


def expected_rgba16(colour, depth, pixels):
    widen = 257 if depth == 8 else 1
    out = []
    for px in pixels:
        px = [s * widen for s in px]
        if colour == "L":
            px = [px[0], px[0], px[0], 65535]
        elif colour == "LA":
            px = [px[0], px[0], px[0], px[1]]
        elif colour == "RGB":
            px = px + [65535]
        out.append(tuple(px))
    return out


def magick_rgba16(path):
    raw = subprocess.run(
        ["convert", path, "-depth", "16", "-endian", "MSB", "-alpha", "on", "rgba:-"],
        check=True,
        capture_output=True,
    ).stdout
    values = struct.unpack(">%dH" % (len(raw) // 2), raw)
    return [tuple(values[i:i + 4]) for i in range(0, len(values), 4)]


def pillow_rgba8(path):
    raw = Image.open(path).convert("RGBA").tobytes()
    return [tuple(raw[i:i + 4]) for i in range(0, len(raw), 4)]


def ffmpeg_rgba8(path):
    raw = subprocess.run(
        ["ffmpeg", "-v", "error", "-i", path, "-f", "rawvideo", "-pix_fmt", "rgba", "-"],
        check=True,
        capture_output=True,
    ).stdout
    return [tuple(raw[i:i + 4]) for i in range(0, len(raw), 4)]


def downgrade(pixels16):
    return [tuple(round(s / 257) for s in px) for px in pixels16]


def check(name, got, want):
    if got != want:
        first = next(i for i, (g, w) in enumerate(zip(got, want)) if g != w)
        print("FAIL", name, "pixel", first, got[first], want[first])
        return False
    print("ok  ", name)
    return True


def main():
    ok = True
    with tempfile.TemporaryDirectory() as tmp:
        for colour in COLOUR_TYPES:
            for depth in (8, 16):
                pixels = samples(COLOUR_TYPES[colour][1], depth)
                source = os.path.join(tmp, f"{colour}{depth}.png")
                write_png(source, colour, depth, pixels)
                want16 = expected_rgba16(colour, depth, pixels)
                want8 = downgrade(want16)
                for target in ("tga", "pnm", "qoi"):
                    out = os.path.join(tmp, f"{colour}{depth}.{target}")
                    subprocess.run(
                        [IQLEB, "convert", source, "--to", target, "-o", out],
                        check=True,
                        capture_output=True,
                    )
                    label = f"{colour}{depth}->{target}"
                    if target == "pnm":
                        ok &= check(label + " imagemagick", magick_rgba16(out), want16)
                    elif target == "tga":
                        ok &= check(label + " imagemagick", downgrade(magick_rgba16(out)), want8)
                    if target != "pnm" or (depth == 8 and colour in ("L", "RGB")):
                        ok &= check(label + " pillow", pillow_rgba8(out), want8)
                    if depth == 8 or target != "pnm":
                        ok &= check(label + " ffmpeg", ffmpeg_rgba8(out), want8)
    sys.exit(0 if ok else 1)


main()
