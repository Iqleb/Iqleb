import argparse
import datetime as dt
import decimal
import json
import os
import random
import sys

os.environ["TZ"] = "UTC"

import pyarrow as pa
import pyarrow.orc as po
import pyorc

decimal.getcontext().prec = 100
EPOCH = dt.datetime(1970, 1, 1)
PYARROW_COMPRESSIONS = ["uncompressed", "snappy", "zlib", "lz4", "zstd"]
PYORC_COMPRESSIONS = {
    "uncompressed": pyorc.CompressionKind.NONE,
    "snappy": pyorc.CompressionKind.SNAPPY,
    "zlib": pyorc.CompressionKind.ZLIB,
    "lz4": pyorc.CompressionKind.LZ4,
    "zstd": pyorc.CompressionKind.ZSTD,
}
NS = 1_000_000_000


class NanosecondConverter(pyorc.converters.ORCConverter):
    @staticmethod
    def to_orc(value, timezone):
        return value // NS, value % NS

    @staticmethod
    def from_orc(seconds, nanoseconds, timezone):
        return seconds * NS + nanoseconds


def render_timestamp(nanos):
    if nanos is None:
        return '""'
    micros = nanos // 1000 if nanos >= 0 else -(-nanos // 1000)
    seconds, fraction = divmod(micros, 1_000_000)
    moment = (EPOCH + dt.timedelta(seconds=seconds)).strftime("%Y-%m-%dT%H:%M:%S")
    if fraction == 0:
        return moment
    if fraction % 1000 == 0:
        return f"{moment}.{fraction // 1000:03d}"
    return f"{moment}.{fraction:06d}"


def render_decimal(value, scale):
    if value is None:
        return '""'
    return f"{value:.{scale}f}"


def write_csv(path, header, cells):
    with open(path, "w", newline="") as handle:
        handle.write(header + "\n")
        for cell in cells:
            handle.write(cell + "\n")


def draw_fraction(rng, unit, fractional_rate, full_precision=False):
    if rng.random() >= fractional_rate:
        return 0
    style = 1.0 if full_precision else rng.random()
    if unit == "us":
        if style < 0.2:
            return rng.randrange(1, 1000) * 1_000
        return rng.randrange(1, 1_000_000) * 1_000
    if style < 0.15:
        return rng.randrange(1, 1000) * 1_000_000
    if style < 0.35:
        return rng.randrange(1, 1_000_000) * 1_000
    return rng.randrange(1, NS)


def draw_timestamps(rng, rows, unit, null_rate, mixed=False):
    fractional_rate = rng.choice([0.0, 0.1, 0.5, 0.9, 1.0, rng.random()])
    shape = rng.choice(["random", "sorted", "runs", "outliers", "narrow"])
    if mixed:
        fractional_rate = rng.uniform(0.3, 0.7)
        shape = "random"
    low, high = -2_208_988_800, 9_000_000_000
    if unit == "ns":
        low, high = -9_000_000_000, 9_000_000_000
    seconds = rng.randrange(low, high)
    step = rng.choice([1, 60, 3600, 86400])
    values = []
    for _ in range(rows):
        if null_rate and rng.random() < null_rate:
            values.append(None)
            continue
        if shape == "random":
            seconds = rng.randrange(low, high)
        elif shape == "sorted":
            seconds += rng.randrange(0, step * 3)
            if seconds >= high:
                seconds = low + seconds - high
        elif shape == "runs":
            if rng.random() < 0.2:
                seconds = rng.randrange(low, high)
        elif shape == "outliers":
            seconds = rng.randrange(1_000_000_000, 1_000_000_400)
            if rng.random() < 0.03:
                seconds = rng.randrange(low, high)
        else:
            seconds = rng.randrange(-5, 5)
        values.append(seconds * NS + draw_fraction(rng, unit, fractional_rate, mixed))
    return values


def write_arrow_timestamps(path, values, unit, compression, rng):
    divisor = 1000 if unit == "us" else 1
    array = pa.array(
        [None if v is None else v // divisor for v in values], pa.int64()
    ).cast(pa.timestamp(unit))
    table = pa.table({"t": array})
    po.write_table(
        table,
        path,
        compression=compression,
        stripe_size=rng.choice([4096, 65536, 64 * 1024 * 1024]),
        row_index_stride=rng.choice([1000, 10000]),
        batch_size=rng.choice([64, 1024, 4096]),
    )


def write_orc_timestamps(path, values, unit, compression, rng):
    with open(path, "wb") as handle:
        writer = pyorc.Writer(
            handle,
            "struct<t:timestamp>",
            compression=PYORC_COMPRESSIONS[compression],
            stripe_size=rng.choice([4096, 65536, 64 * 1024 * 1024]),
            batch_size=rng.choice([64, 1024, 4096]),
            converters={pyorc.TypeKind.TIMESTAMP: NanosecondConverter},
        )
        for value in values:
            writer.write((value,))
        writer.close()


def read_back_timestamps_ns(path):
    table = po.read_table(path)
    column = table.column(0).combine_chunks()
    as_int = column.cast(pa.timestamp("ns")).cast(pa.int64())
    return as_int.to_pylist()


def timestamp_case(seed, index, out, max_rows):
    rng = random.Random(f"{seed}/{index}")
    mixed = index % 4 == 0
    writer = "pyarrow" if mixed else ["pyarrow", "pyorc"][index % 2]
    unit = "us" if mixed else rng.choice(["us", "ns"])
    rows = rng.choice(
        [rng.randrange(1, 40), rng.randrange(1, 1000), rng.randrange(1, 20001), 20000]
    )
    if mixed:
        rows = rng.randrange(15, 400)
    rows = min(rows, max_rows)
    null_rate = rng.choice([0, 0, 0.05, 0.5])
    compression = rng.choice(PYARROW_COMPRESSIONS)
    values = draw_timestamps(rng, rows, unit, null_rate, mixed)
    path = os.path.join(out, f"ts_{writer}_{unit}_{compression}_{index:04d}.orc")
    if writer == "pyarrow":
        write_arrow_timestamps(path, values, unit, compression, rng)
    else:
        write_orc_timestamps(path, values, unit, compression, rng)
    back = read_back_timestamps_ns(path)
    if back != values:
        print(f"note {path}: pyarrow reads {sum(a != b for a, b in zip(values, back))} values other than written", file=sys.stderr)
    write_csv(path[:-4] + ".csv", "t", [render_timestamp(v) for v in back])
    return path


def draw_decimals(rng, rows, precision, scale, null_rate):
    limit = 10**precision - 1
    shape = rng.choice(["random", "small", "runs", "extremes"])
    values = []
    previous = 0
    for _ in range(rows):
        if null_rate and rng.random() < null_rate:
            values.append(None)
            continue
        if shape == "random":
            unscaled = rng.randrange(-limit, limit + 1)
        elif shape == "small":
            unscaled = rng.randrange(-min(limit, 1000), min(limit, 1000) + 1)
        elif shape == "runs":
            if rng.random() < 0.1:
                previous = rng.randrange(-limit, limit + 1)
            unscaled = previous
        else:
            unscaled = rng.choice([limit, -limit, 0, 1, -1])
        values.append(decimal.Decimal(unscaled).scaleb(-scale))
    return values


def decimal_case(seed, index, out, precisions, max_rows):
    rng = random.Random(f"{seed}/dec/{index}")
    precision = precisions[index % len(precisions)]
    scale = rng.randrange(0, precision + 1)
    rows = rng.choice([rng.randrange(1, 30), rng.randrange(1, 3000), 5000])
    rows = min(rows, max_rows)
    null_rate = rng.choice([0, 0, 0.1, 0.5])
    compression = rng.choice(PYARROW_COMPRESSIONS)
    values = draw_decimals(rng, rows, precision, scale, null_rate)
    path = os.path.join(out, f"dec_p{precision}_s{scale}_{compression}_{index:04d}.orc")
    with open(path, "wb") as handle:
        writer = pyorc.Writer(
            handle,
            f"struct<d:decimal({precision},{scale})>",
            compression=PYORC_COMPRESSIONS[compression],
            stripe_size=rng.choice([4096, 65536, 64 * 1024 * 1024]),
            batch_size=rng.choice([64, 1024, 4096]),
        )
        for value in values:
            writer.write((value,))
        writer.close()
    with open(path, "rb") as handle:
        back = [row[0] for row in pyorc.Reader(handle)]
    if back != values:
        os.remove(path)
        print(f"skip {path}: pyorc read-back differs", file=sys.stderr)
        return None
    write_csv(path[:-4] + ".csv", "d", [render_decimal(v, scale) for v in back])
    return path


def fixed_cases(out):
    values = [
        "1954-06-11T04:27:22.896626", "2000-12-24T04:31:11", "2005-10-28T07:33:29",
        "2073-06-19T12:32:27.332276", "2022-11-04T04:21:12.270611",
        "1996-10-30T01:43:19.403296", "2060-12-14T09:49:03", "1914-08-19T00:09:07",
        "2058-09-30T05:59:46.745912", "2041-04-18T00:24:52.669254",
        "1931-03-15T18:32:37", "1989-04-19T04:01:16.440696", "2098-06-13T23:21:20",
        "2109-12-22T11:28:24", "2072-02-10T11:35:25.341315", "1986-10-17T19:26:40",
        "1947-12-09T22:41:38", "2019-10-14T13:49:02.011674",
        "1983-01-14T18:00:18.958435", "1928-06-25T02:18:33",
    ]
    nanos = [
        (dt.datetime.fromisoformat(v) - EPOCH) // dt.timedelta(microseconds=1) * 1000
        for v in values
    ]
    for compression in PYARROW_COMPRESSIONS:
        table = pa.table({"t": pa.array([n // 1000 for n in nanos], pa.int64()).cast(pa.timestamp("us"))})
        path = os.path.join(out, f"mixed_us_{compression}.orc")
        po.write_table(table, path, compression=compression)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("kind", choices=["timestamps", "decimals", "fixed"])
    parser.add_argument("--seed", default="2869")
    parser.add_argument("--count", type=int, default=10)
    parser.add_argument("--out", required=True)
    parser.add_argument("--max-rows", type=int, default=20000)
    parser.add_argument("--min-precision", type=int, default=1)
    parser.add_argument("--max-precision", type=int, default=18)
    args = parser.parse_args()
    os.makedirs(args.out, exist_ok=True)
    produced = []
    if args.kind == "fixed":
        fixed_cases(args.out)
        return
    for index in range(args.count):
        if args.kind == "timestamps":
            produced.append(timestamp_case(args.seed, index, args.out, args.max_rows))
        elif args.kind == "decimals":
            produced.append(
                decimal_case(
                    args.seed, index, args.out,
                    list(range(args.min_precision, args.max_precision + 1)),
                    args.max_rows,
                )
            )
    print(json.dumps({"written": len([p for p in produced if p])}))


main()
