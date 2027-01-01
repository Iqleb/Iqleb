from __future__ import annotations

import gzip
import io
import tarfile

from . import Member, derive, per_index

BODY_BYTES = 48


@per_index("tar-reader")
def tar_reader_file(seed: int, index: int) -> Member:
    rng = derive(seed, "tar_reader", index)
    files = rng.randrange(8, 400)
    links = rng.randrange(1, files + 1)
    raw = io.BytesIO()
    with tarfile.open(fileobj=raw, mode="w", format=tarfile.USTAR_FORMAT) as tar:
        for number in range(files):
            info = tarfile.TarInfo(f"dir{number % 7}/file{number}.txt")
            info.size = BODY_BYTES
            tar.addfile(info, io.BytesIO(rng.randbytes(BODY_BYTES)))
        for number in range(links):
            info = tarfile.TarInfo(f"links/link{number}.txt")
            info.type = tarfile.LNKTYPE
            target = rng.randrange(files)
            info.linkname = f"dir{target % 7}/file{target}.txt"
            tar.addfile(info)
    packed = io.BytesIO()
    with gzip.GzipFile(fileobj=packed, mode="wb", mtime=0) as stream:
        stream.write(raw.getvalue())
    return f"tar_reader_{index:04d}.tar.gz", packed.getvalue()
