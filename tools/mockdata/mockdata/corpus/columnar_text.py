from __future__ import annotations

import pyarrow as pa
import pyarrow.parquet as pq
import pyorc

from . import Member, derive, per_index

ROWS = (1, 2, 17, 1000, 8191, 8192, 8193, 20000)
COMPRESSIONS = ("none", "snappy", "gzip", "zstd")
WRITERS = (
    "parquet_dictionary",
    "parquet_plain",
    "parquet_delta",
    "ipc_plain",
    "ipc_dictionary",
    "orc",
    "parquet_one_value",
    "ipc_one_value",
)
ORC_COMPRESSIONS = (pyorc.CompressionKind.NONE, pyorc.CompressionKind.ZLIB, pyorc.CompressionKind.SNAPPY, pyorc.CompressionKind.ZSTD)


def words(rng, rows: int, kind: int) -> list[str]:
    if kind == 0:
        return [rng.choice(("DE", "FR", "US", "active", "inactive", "pending")) for _ in range(rows)]
    if kind == 1:
        return [f"user_{rng.randrange(10**6)}" for _ in range(rows)]
    if kind == 2:
        return [f"w{rng.randrange(50)}" * rng.randrange(1, 400) for _ in range(rows)]
    return [rng.choice(("", "é", "日本語", "x" * 20000)) if rng.random() < 0.02 else f"v{i % 7}" for i in range(rows)]


def table(rng, rows: int, kind: int) -> pa.Table:
    text = words(rng, rows, kind)
    return pa.table(
        {
            "id": pa.array(range(rows), pa.int64()),
            "s": pa.array(text),
            "n": pa.array([None if rng.random() < 0.1 else value for value in text], pa.string()),
            "f": pa.array([index * 0.5 for index in range(rows)]),
        }
    )


def orc_bytes(rng, text: list[str]) -> bytes:
    sink = pa.BufferOutputStream()
    with pyorc.Writer(
        sink,
        "struct<id:bigint,s:string,f:double>",
        dict_key_size_threshold=rng.choice((0.0, 0.8, 1.0)),
        compression=rng.choice(ORC_COMPRESSIONS),
        stripe_size=rng.choice((1 << 20, 64 << 20)),
    ) as writer:
        for index, value in enumerate(text):
            writer.write((index, value, index * 0.5))
    return sink.getvalue().to_pybytes()


def one_value_table(rng, rows: int) -> pa.Table:
    wide = "".join(rng.choices("abcdefgh", k=rng.choice((1, 200, 2000))))
    values = pa.array([wide, "b"])
    keys = pa.array([0] * rows, pa.int32())
    return pa.table({"s": pa.DictionaryArray.from_arrays(keys, values)})


@per_index("columnar_text")
def columnar_text_file(seed: int, index: int) -> Member:
    rng = derive(seed, "columnar_text", index)
    writer = WRITERS[index % len(WRITERS)]
    kind = rng.randrange(4)
    rows = rng.choice(ROWS)
    if writer.endswith("_one_value"):
        data = one_value_table(rng, rows)
        sink = pa.BufferOutputStream()
        if writer.startswith("parquet"):
            pq.write_table(data, sink, compression=rng.choice(COMPRESSIONS), use_dictionary=True)
            return f"columnar_text_{index:04d}_{writer}.parquet", sink.getvalue().to_pybytes()
        options = pa.ipc.IpcWriteOptions(compression=rng.choice((None, "zstd", "lz4")))
        with pa.ipc.new_file(sink, data.schema, options=options) as out:
            out.write_table(data, max_chunksize=rows)
        return f"columnar_text_{index:04d}_{writer}.arrow", sink.getvalue().to_pybytes()
    if writer == "orc":
        return f"columnar_text_{index:04d}_orc.orc", orc_bytes(rng, words(rng, rows, kind))
    data = table(rng, rows, kind)
    sink = pa.BufferOutputStream()
    if writer.startswith("parquet"):
        options = {
            "compression": rng.choice(COMPRESSIONS),
            "row_group_size": rng.choice((1024, 5000, 100000)),
            "data_page_version": rng.choice(("1.0", "2.0")),
            "use_dictionary": writer == "parquet_dictionary",
        }
        if writer == "parquet_delta":
            options["column_encoding"] = {"s": "DELTA_BYTE_ARRAY", "n": "DELTA_LENGTH_BYTE_ARRAY", "id": "DELTA_BINARY_PACKED"}
        pq.write_table(data, sink, **options)
        return f"columnar_text_{index:04d}_{writer}.parquet", sink.getvalue().to_pybytes()
    if writer == "ipc_dictionary":
        data = data.set_column(1, "s", data["s"].dictionary_encode()).set_column(2, "n", data["n"].dictionary_encode())
    options = pa.ipc.IpcWriteOptions(compression=rng.choice((None, "zstd", "lz4")))
    with pa.ipc.new_file(sink, data.schema, options=options) as out:
        out.write_table(data, max_chunksize=rng.choice((1000, 8192, 100000)))
    return f"columnar_text_{index:04d}_{writer}.arrow", sink.getvalue().to_pybytes()
