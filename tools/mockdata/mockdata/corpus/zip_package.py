from __future__ import annotations

import io
import warnings
import zipfile

from . import Member, derive, per_index

LAYOUTS = (
    "plain",
    "archive_comment",
    "entry_comments",
    "extra_fields",
    "zip64",
    "streamed",
    "self_extracting",
    "padded",
    "updated",
)
SCALE = 8


class _Stream:
    def __init__(self) -> None:
        self.data = bytearray()

    def write(self, chunk: bytes) -> int:
        self.data += chunk
        return len(chunk)

    def flush(self) -> None:
        pass


@per_index("zip-package")
def zip_package_file(seed: int, index: int) -> Member:
    layout = LAYOUTS[index % len(LAYOUTS)]
    cycle, size = divmod(index // len(LAYOUTS), 2)
    entries = derive(seed, "zip_package", "entries", index % len(LAYOUTS), cycle).randrange(8, 24)
    entries *= SCALE if size else 1
    rng = derive(seed, "zip_package", index)
    stream = _Stream() if layout == "streamed" else io.BytesIO()
    with zipfile.ZipFile(stream, "w") as archive, warnings.catch_warnings():
        warnings.filterwarnings("ignore", "Duplicate name")
        if layout == "archive_comment":
            archive.comment = rng.randbytes(rng.randrange(1, 64)).hex().encode()
        for number in range(entries):
            repeats = layout == "updated" and number % 4 == 3
            info = zipfile.ZipInfo(f"part{number - 1 if repeats else number}.xml", (2020, 1, 1, 0, 0, 0))
            info.create_system = 3
            info.compress_type = rng.choice((zipfile.ZIP_STORED, zipfile.ZIP_DEFLATED))
            if layout == "entry_comments":
                info.comment = f"revision {rng.randrange(100)}".encode()
            if layout == "extra_fields":
                info.extra = b"\xfe\xca\x04\x00" + rng.randbytes(4)
            with archive.open(info, "w", force_zip64=layout == "zip64") as part:
                part.write(rng.randbytes(8) * rng.randrange(8, 24))
    data = bytes(stream.data) if isinstance(stream, _Stream) else stream.getvalue()
    if layout == "self_extracting":
        data = b"#!/bin/sh\nexec unzip \"$0\"\n" + data
    if layout == "padded":
        data += bytes(-len(data) % 512)
    return f"zip_package_{index:04d}.zip", data
