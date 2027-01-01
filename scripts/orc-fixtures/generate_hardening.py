import argparse
import io
import json
import os
import subprocess
import tempfile
import zoneinfo
from datetime import datetime, timezone
from decimal import Decimal, getcontext

os.environ["TZ"] = "UTC"

import pyarrow.orc as po
import pyorc

getcontext().prec = 80

SCALES = [0, 3, 6, 7, 10, 11, 18, 19, 38]
WITHIN_DEFAULT = [0, 3, 6, 7, 10]
DEFAULT_SCALE = 10
RECORDED_SCALE = 6
ISSUE_WALLS = [
    "1900-01-01 00:00:00",
    "1883-11-17 12:00:00",
    "1850-06-15 12:30:45",
    "1905-01-01 00:00:00",
    "1907-01-01 00:00:00",
]
DST_WALLS = [
    "2037-07-01 12:00:00",
    "2099-07-01 12:00:00",
    "2100-07-01 12:00:00",
    "2200-07-01 12:00:00",
    "2200-12-01 12:00:00",
]
DST_ZONES = ["America/Los_Angeles", "Europe/Berlin", "Australia/Sydney"]
DST_INSTANTS = [
    (2037, 7, 1),
    (2099, 7, 1),
    (2100, 1, 1),
    (2100, 7, 1),
    (2200, 1, 1),
    (2200, 7, 1),
    (2200, 12, 1),
]
PATCHED_BASE_HEADER = b"\x82\x63"
WIDTH_CODES = {"smallint": {24: 23, 32: 27, 64: 31}, "int": {40: 28, 64: 31}}
OUTLIERS = {"smallint": 30000, "int": 1_000_000_000}


def varint(n):
    out = bytearray()
    while True:
        low = n & 0x7F
        n >>= 7
        if n:
            out.append(low | 0x80)
        else:
            out.append(low)
            return bytes(out)


def read_varint(data, i):
    n = 0
    shift = 0
    while True:
        b = data[i]
        i += 1
        n |= (b & 0x7F) << shift
        shift += 7
        if not b & 0x80:
            return n, i


def type_entry(precision, scale):
    return bytes([0x22, 0x08, 0x08, 0x0E, 0x20, 0x00, 0x28, precision, 0x30, scale])


def rewrite_footer(data, replacements):
    ps_len = data[-1]
    ps = data[-1 - ps_len : -1]
    assert ps[0] == 0x08
    footer_len, after = read_varint(ps, 1)
    start = len(data) - 1 - ps_len - footer_len
    footer = data[start : len(data) - 1 - ps_len]
    for old, new in replacements:
        assert footer.count(old) == 1, old
        footer = footer.replace(old, new)
    ps = b"\x08" + varint(len(footer)) + ps[after:]
    assert len(ps) == ps_len
    return data[:start] + footer + ps + bytes([len(ps)])


def write_unspecified(path, columns, rows, recorded):
    schema = "struct<%s>" % ",".join(f"{n}:decimal(38,{s})" for n, s in columns)
    with open(path, "wb") as f:
        with pyorc.Writer(f, schema, compression=pyorc.CompressionKind.NONE) as w:
            for row in rows:
                w.write(tuple(row))
    with open(path, "rb") as f:
        data = f.read()
    replacements = []
    for name, s in columns:
        if name in recorded:
            new = bytes([0x22, 0x04, 0x08, 0x0E, 0x30, recorded[name]])
        else:
            new = bytes([0x22, 0x02, 0x08, 0x0E])
        replacements.append((type_entry(38, s), new))
    with open(path, "wb") as f:
        f.write(rewrite_footer(data, replacements))


def unit(s):
    return Decimal(1).scaleb(-s)


def lossy_column(s):
    q = unit(s)
    integer = Decimal(0) if s == 38 else Decimal(1)
    return [Decimal(0), q, -q, integer + 5 * q, 12345 * q, -98765 * q]


def exact_column(s):
    q = unit(s)
    if s == 0:
        return [Decimal(0), Decimal(1), Decimal(-3), Decimal(2)]
    if s == 38:
        return [Decimal(0), Decimal("0.5"), Decimal("-0.5"), Decimal("0.25")]
    return [
        Decimal(0),
        Decimal("1.2").quantize(q),
        Decimal("-3.5").quantize(q),
        Decimal("0.25").quantize(q),
    ]


RECORDED_VALUES = [
    Decimal(0),
    Decimal("1.234567891234"),
    Decimal("-0.000001234567"),
    Decimal("5.5"),
    Decimal(0),
    Decimal(0),
]


def write_csv(path, header, columns, places):
    with open(path, "w", newline="") as handle:
        handle.write(",".join(header) + "\n")
        for row in zip(*columns):
            handle.write(",".join(f"{v:.{p}f}" for v, p in zip(row, places)) + "\n")


def truncated(value, places):
    return value.quantize(unit(places), rounding="ROUND_DOWN")


def unspecified(out):
    exact = [(f"s{s}", s) for s in SCALES]
    exact_data = [exact_column(s) for s in SCALES]
    path = f"{out}/unspecified_exact.orc"
    write_unspecified(path, exact, list(zip(*exact_data)), {})
    write_csv(
        f"{out}/unspecified_exact.csv", [n for n, _ in exact], exact_data, [DEFAULT_SCALE] * len(exact)
    )
    table = po.read_table(path)
    for (name, _), want in zip(exact, exact_data):
        for got, value in zip(table.column(name).to_pylist(), want):
            assert got == truncated(value, 6), (name, got, value)

    within = [(f"s{s}", s) for s in WITHIN_DEFAULT] + [("rec12", 12)]
    within_data = [lossy_column(s) for s in WITHIN_DEFAULT] + [RECORDED_VALUES]
    path = f"{out}/unspecified_within_default.orc"
    write_unspecified(path, within, list(zip(*within_data)), {"rec12": RECORDED_SCALE})
    shown = within_data[:-1] + [[truncated(v, RECORDED_SCALE) for v in RECORDED_VALUES]]
    write_csv(
        f"{out}/unspecified_within_default.csv",
        [n for n, _ in within],
        shown,
        [DEFAULT_SCALE] * (len(within) - 1) + [RECORDED_SCALE],
    )
    table = po.read_table(path)
    for (name, _), want in zip(within, within_data):
        assert table.schema.field(name).type.scale == 6, name
        for got, value in zip(table.column(name).to_pylist(), want):
            assert got == truncated(value, 6), (name, got, value)

    for s in (11, 19, 38):
        column = (f"s{s}", s)
        write_unspecified(
            f"{out}/unspecified_loses_digits_s{s}.orc", [column], [(v,) for v in lossy_column(s)], {}
        )

    overflow = [("ov38", 0), ("ov29", 1)]
    overflow_data = [[Decimal("9" * 38), Decimal(1)], [Decimal(10) ** 28, Decimal(1)]]
    write_unspecified(
        f"{out}/unspecified_overflow.orc", overflow, list(zip(*overflow_data)), {}
    )


def dst_zones(out):
    for zone in DST_ZONES:
        name = zone.replace("/", "_").lower()
        tz = zoneinfo.ZoneInfo(zone)
        instants = [datetime(y, m, d, 12, tzinfo=timezone.utc) for y, m, d in DST_INSTANTS]
        path = f"{out}/dst_{name}.orc"
        with open(path, "wb") as f:
            with pyorc.Writer(f, "struct<t:timestamp>", timezone=tz) as writer:
                for instant in instants:
                    writer.write((instant,))
        walls = [i.astimezone(tz).replace(tzinfo=None).isoformat() for i in instants]
        assert [str(v) for v in po.read_table(path).column("t").to_pylist()] == [
            w.replace("T", " ") for w in walls
        ]
        with open(f"{out}/dst_{name}.txt", "w") as f:
            f.write("t\n" + "".join(w + "\n" for w in walls))


def rle_v2(out):
    for kind, big in OUTLIERS.items():
        values = [i % 4 for i in range(100)]
        for row, extra in ((10, 0), (50, 1000), (90, 2000)):
            values[row] = big + extra
        buffer = io.BytesIO()
        with pyorc.Writer(
            buffer, f"struct<x:{kind}>", compression=pyorc.CompressionKind.NONE
        ) as writer:
            for value in values:
                writer.write((value,))
        data = buffer.getvalue()
        assert data.count(PATCHED_BASE_HEADER) == 1
        with open(f"{out}/rle_v2_{kind}.orc", "wb") as f:
            f.write(data)
        with open(f"{out}/rle_v2_{kind}.csv", "w") as f:
            f.write("x\n" + "".join(f"{v}\n" for v in values))
        assert po.read_table(f"{out}/rle_v2_{kind}.orc").column("x").to_pylist() == values
        at = data.index(PATCHED_BASE_HEADER)
        for bits, code in WIDTH_CODES[kind].items():
            damaged = data[:at] + bytes([0x80 | (code << 1)]) + data[at + 1 :]
            with open(f"{out}/rle_v2_{kind}_width_{bits}.orc", "wb") as f:
                f.write(damaged)


def java(zone, *args):
    return subprocess.run(
        ["java", f"-Duser.timezone={zone}", *args],
        check=True,
        capture_output=True,
        text=True,
        stdin=subprocess.DEVNULL,
    ).stdout


def compile_java(jar, classes):
    sources = os.path.join(os.path.dirname(os.path.abspath(__file__)), "java")
    os.makedirs(classes, exist_ok=True)
    subprocess.run(
        ["javac", "-cp", jar, "-d", classes]
        + [os.path.join(sources, name) for name in os.listdir(sources)],
        check=True,
        capture_output=True,
        stdin=subprocess.DEVNULL,
    )


def drop_checksum(path):
    crc = os.path.join(os.path.dirname(path), "." + os.path.basename(path) + ".crc")
    if os.path.exists(crc):
        os.remove(crc)


def written_by_java(out, jar, classes):
    compile_java(jar, classes)
    class_path = f"{jar}:{classes}"
    for version in ("0.11", "0.12"):
        path = f"{out}/java_longs_v{version.replace('.', '')}.orc"
        java("UTC", "-cp", class_path, "WriteLongs", path, version)
        drop_checksum(path)
    with tempfile.TemporaryDirectory() as tmp:
        for zone, walls, name in (
            ("Asia/Kolkata", ISSUE_WALLS, "java_walls_asia_kolkata"),
            ("America/Los_Angeles", ISSUE_WALLS, "java_walls_america_los_angeles"),
            ("America/Los_Angeles", DST_WALLS, "java_dst_america_los_angeles"),
            ("Europe/Berlin", DST_WALLS, "java_dst_europe_berlin"),
            ("Australia/Sydney", DST_WALLS, "java_dst_australia_sydney"),
        ):
            source = os.path.join(tmp, "walls.txt")
            with open(source, "w") as f:
                f.write("\n".join(walls) + "\n")
            path = f"{out}/{name}.orc"
            java(zone, "-cp", class_path, "WriteWalls", path, source)
            drop_checksum(path)
            printed = java(zone, "-jar", jar, "data", path)
            rows = [
                json.loads(line)["x"]
                for line in printed.splitlines()
                if line.startswith("{")
            ]
            assert [r[:-2] for r in rows] == walls
            with open(f"{out}/{name}.txt", "w") as f:
                f.write("x\n")
                for wall in walls:
                    f.write(wall.replace(" ", "T") + "\n")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("kind", choices=["unspecified", "rle-v2", "dst-zones", "java"])
    parser.add_argument("--out", required=True)
    parser.add_argument("--jar")
    parser.add_argument("--classes", default=None)
    args = parser.parse_args()
    os.makedirs(args.out, exist_ok=True)
    if args.kind == "unspecified":
        unspecified(args.out)
    elif args.kind == "rle-v2":
        rle_v2(args.out)
    elif args.kind == "dst-zones":
        dst_zones(args.out)
    else:
        classes = args.classes or tempfile.mkdtemp()
        written_by_java(args.out, args.jar, classes)


if __name__ == "__main__":
    main()
