from __future__ import annotations

import io

from PIL import Image

from . import Member, derive, per_index

KINDS = ("tiff", "gif", "apng", "webp")
FRAME_COUNTS = (1, 2, 3, 5, 12, 40, 200, 1_000, 5_000)
TIFF_MODES = ("L", "RGB", "RGBA", "I;16", "P")
SIDES = (1, 2, 3, 5, 8, 13, 17)


def frame(rng, mode: str, width: int, height: int) -> Image.Image:
    size = (width, height)
    if mode == "I;16":
        image = Image.new("I;16", size)
        image.putdata([rng.randrange(0, 65536) for _ in range(width * height)])
        return image
    if mode == "P":
        image = Image.new("P", size)
        image.putpalette([rng.randrange(256) for _ in range(768)])
        image.putdata([rng.randrange(256) for _ in range(width * height)])
        return image
    bands = len(Image.new(mode, (1, 1)).getbands())
    colour = tuple(rng.randrange(256) for _ in range(bands))
    return Image.new(mode, size, colour if bands > 1 else colour[0])


def save(frames: list[Image.Image], fmt: str, **options) -> bytes:
    buffer = io.BytesIO()
    frames[0].save(buffer, format=fmt, save_all=True, append_images=frames[1:], **options)
    return buffer.getvalue()


def tiff(rng, count: int) -> bytes:
    pages = min(count, 40)
    mode = rng.choice(TIFF_MODES)
    frames = [frame(rng, mode, rng.choice(SIDES), rng.choice(SIDES)) for _ in range(pages)]
    return save(frames, "TIFF", compression="raw")


def animation(rng, count: int, fmt: str) -> bytes:
    side = rng.choice(SIDES)
    mode = "RGBA" if fmt in ("PNG", "WEBP") else "P"
    frames = [frame(rng, mode, side, side) for _ in range(count)]
    options = {"duration": 10, "loop": 0}
    if fmt == "WEBP":
        options["lossless"] = True
    return save(frames, fmt, **options)


@per_index("image_fanout")
def image_fanout_file(seed: int, index: int) -> Member:
    rng = derive(seed, "image_fanout", index)
    kind = KINDS[index % len(KINDS)]
    count = rng.choice(FRAME_COUNTS)
    if kind == "tiff":
        return f"image_fanout_{index:04d}.tiff", tiff(rng, count)
    fmt = {"gif": "GIF", "apng": "PNG", "webp": "WEBP"}[kind]
    count = min(count, 200) if kind == "webp" else count
    extension = "png" if kind == "apng" else kind
    return f"image_fanout_{index:04d}.{extension}", animation(rng, count, fmt)
