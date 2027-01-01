import argparse
import pathlib
from datetime import date, datetime, timedelta
from decimal import Decimal

import pyorc

SCHEMA = "struct<id:int,name:string,f:double,b:boolean,d:date,ts:timestamp,dec:decimal(9,2),bin:binary>"
ROWS = 30


def rows():
    for i in range(ROWS):
        yield (
            i,
            None if i % 7 == 0 else f"name_{i}",
            i * 1.5,
            i % 2 == 0,
            date(2020, 1, 1) + timedelta(days=i),
            datetime(2021, 1, 1, 0, 0, i),
            Decimal(i) / 100,
            bytes([i, i + 1]),
        )


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", required=True, type=pathlib.Path)
    out = parser.parse_args().out
    out.mkdir(parents=True, exist_ok=True)
    path = out / "all_kinds.orc"
    with open(path, "wb") as handle:
        writer = pyorc.Writer(handle, SCHEMA, compression=pyorc.CompressionKind.NONE)
        for row in rows():
            writer.write(row)
        writer.close()
    print(path, path.stat().st_size)
    for kind in ("zlib", "snappy"):
        compressed = out / f"all_kinds_{kind}.orc"
        with open(compressed, "wb") as handle:
            writer = pyorc.Writer(handle, SCHEMA, compression=getattr(pyorc.CompressionKind, kind.upper()))
            for row in rows():
                writer.write(row)
            writer.close()
    for kind in ("none", "zlib"):
        nulls = out / f"all_null_numbers_{kind}.orc"
        with open(nulls, "wb") as handle:
            writer = pyorc.Writer(
                handle,
                "struct<id:int,f:double,d:date,dec:decimal(9,2)>",
                compression=getattr(pyorc.CompressionKind, kind.upper()),
            )
            for i in range(ROWS):
                writer.write((i, None, None, None))
            writer.close()
    with open(out / "all_null_root.orc", "wb") as handle:
        writer = pyorc.Writer(
            handle,
            "struct<id:int,f:double>",
            compression=pyorc.CompressionKind.NONE,
        )
        for _ in range(ROWS):
            writer.write(None)
        writer.close()


main()
