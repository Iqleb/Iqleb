from __future__ import annotations

import io
import zipfile

from . import Member, derive, per_index

KINDS = ("stored", "deflated", "symlink", "directory", "fifo", "empty")
SYMLINK_MODE = 0o120777 << 16
FIFO_MODE = 0o010644 << 16
FILE_MODE = 0o100644 << 16


@per_index("zip-reader")
def zip_reader_file(seed: int, index: int) -> Member:
    rng = derive(seed, "zip_reader", index)
    entries = rng.randrange(8, 400)
    raw = io.BytesIO()
    with zipfile.ZipFile(raw, "w") as archive:
        for number in range(entries):
            kind = KINDS[rng.randrange(len(KINDS))]
            name = f"dir{number % 7}/entry{number}"
            info = zipfile.ZipInfo(name + ("/" if kind == "directory" else ""), (2020, 1, 1, 0, 0, 0))
            info.create_system = 3
            info.external_attr = FILE_MODE
            body = b""
            info.compress_type = zipfile.ZIP_STORED
            if kind == "stored":
                body = rng.randbytes(rng.randrange(16, 64))
            elif kind == "deflated":
                info.compress_type = zipfile.ZIP_DEFLATED
                body = rng.randbytes(16) * rng.randrange(8, 64)
            elif kind == "symlink":
                info.external_attr = SYMLINK_MODE
                body = b"../target"
            elif kind == "directory":
                info.external_attr = (0o040755 << 16) | 0x10
            elif kind == "fifo":
                info.external_attr = FIFO_MODE
            archive.writestr(info, body)
    return f"zip_reader_{index:04d}.zip", raw.getvalue()
