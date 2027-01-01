from __future__ import annotations

import gzip
import io
import tarfile

from . import Member, derive, per_index

KINDS = ("file", "directory", "symlink", "hardlink", "chain", "fifo", "pax")


@per_index("tar-reader-entries")
def tar_reader_entries_file(seed: int, index: int) -> Member:
    rng = derive(seed, "tar_reader_entries", index)
    entries = rng.randrange(8, 400)
    raw = io.BytesIO()
    files: list[str] = []
    links: list[str] = []
    with tarfile.open(fileobj=raw, mode="w", format=tarfile.PAX_FORMAT) as tar:
        for number in range(entries):
            kind = KINDS[rng.randrange(len(KINDS))]
            if not files:
                kind = "file"
            name = f"dir{number % 7}/entry{number}"
            info = tarfile.TarInfo(name)
            body = b""
            if kind == "file":
                body = rng.randbytes(rng.randrange(16, 600))
                info.size = len(body)
                files.append(name)
            elif kind == "directory":
                info.type = tarfile.DIRTYPE
            elif kind == "symlink":
                info.type = tarfile.SYMTYPE
                info.linkname = "../target"
                body = rng.randbytes(rng.randrange(0, 700))
                info.size = len(body)
            elif kind == "hardlink":
                info.type = tarfile.LNKTYPE
                info.linkname = files[rng.randrange(len(files))]
                links.append(name)
            elif kind == "chain":
                info.type = tarfile.LNKTYPE
                info.linkname = (links or files)[rng.randrange(len(links or files))]
                links.append(name)
            elif kind == "fifo":
                info.type = tarfile.FIFOTYPE
                body = rng.randbytes(rng.randrange(0, 700))
                info.size = len(body)
            else:
                info.pax_headers = {"comment": "x"}
                body = rng.randbytes(rng.randrange(1, 64))
                info.size = len(body)
                files.append(name)
            tar.addfile(info, io.BytesIO(body))
    packed = io.BytesIO()
    with gzip.GzipFile(fileobj=packed, mode="wb", mtime=0) as stream:
        stream.write(raw.getvalue())
    return f"tar_reader_entries_{index:04d}.tar.gz", packed.getvalue()
