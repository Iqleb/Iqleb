#!/usr/bin/env python3
"""Generates a matrix of small Parquet test fixtures across diverse writers and schemas."""

import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.abspath(os.path.join(HERE, "..", "..", "core", "tests", "fixtures", "parquet-matrix"))

# ---------------------------------------------------------------------------
# Writer imports — every writer optional.
# ---------------------------------------------------------------------------

def _import(name):
    try:
        return __import__(name)
    except ImportError as e:
        print(f"  (writer {name} unavailable: {e})")
        return None

def _import_parquet():
    try:
        import pyarrow.parquet as _pq
        return _pq
    except ImportError as e:
        print(f"  (writer pyarrow unavailable: {e})")
        return None

pa = _import("pyarrow")
pq = _import_parquet()
duckdb = _import("duckdb")
pl = _import("polars")
fp = _import("fastparquet")
pd = _import("pandas")

if pa is None or pq is None:
    print("pyarrow is the fixture oracle and the baseline writer; cannot continue")
    sys.exit(1)

# Data shapes

ROWS = 150


def people_table():
    """A people-like table: every taxonomy scalar Iqleb keeps unchanged."""
    n = ROWS
    return pa.table(
        {
            "id": pa.array(range(n), type=pa.int64()),
            "name": pa.array([f"person_{i}" for i in range(n)], type=pa.string()),
            "score": pa.array([i * 1.5 for i in range(n)], type=pa.float64()),
            "active": pa.array([i % 2 == 0 for i in range(n)], type=pa.bool_()),
            "birth": pa.array(
                [pa.scalar(f"1990-{1 + i % 12:02d}-15").cast(pa.date32()) for i in range(n)]
            ),
            "seen": pa.array(
                [pa.scalar(f"2024-01-{1 + i % 28:02d} 10:30:00").cast(pa.timestamp("us")) for i in range(n)]
            ),
        }
    )


def nested_table():
    n = ROWS
    structs = pa.array(
        [{"city": f"city_{i % 7}", "zip": i % 1000} for i in range(n)],
        type=pa.struct([("city", pa.string()), ("zip", pa.int64())]),
    )
    lists = pa.array([[i, i + 1], [i], []] for i in range(n))
    maps = pa.array(
        [{"k": f"key_{i % 3}", "v": str(i)} for i in range(n)],
        type=pa.map_(pa.string(), pa.string()),
    )
    return pa.table({"id": pa.array(range(n)), "home": structs, "nums": lists, "tags": maps})


def decimal_ts_table():
    from decimal import Decimal
    n = ROWS
    return pa.table(
        {
            "id": pa.array(range(n)),
            "amount": pa.array([Decimal(f"{i}.25") for i in range(n)], type=pa.decimal128(9, 2)),
            "seen": pa.array(
                [pa.scalar(f"2024-01-{1 + i % 28:02d} 12:00:00").cast(pa.timestamp("us")) for i in range(n)]
            ),
            "day": pa.array(
                [pa.scalar(f"2020-{1 + i % 12:02d}-01").cast(pa.date32()) for i in range(n)]
            ),
        }
    )


def wide_table(cols=24):
    n = 30
    return pa.table({f"col_{c:02d}": pa.array(range(n), type=pa.int64()) for c in range(cols)})


def evolved_table():
    n = ROWS
    # A later schema than `people_table`'s: an added column plus a renamed one.
    return pa.table(
        {
            "id": pa.array(range(n)),
            "name": pa.array([f"person_{i}" for i in range(n)]),
            "score": pa.array([i * 1.5 for i in range(n)]),
            "added_later": pa.array([f"new_{i}" for i in range(n)]),
        }
    )


SIZES = ["XS", "S", "M", "L", "XL"]


def sizes_dictionary(indices):
    return pa.DictionaryArray.from_arrays(pa.array(indices, type=pa.int8()), pa.array(SIZES))


# ---------------------------------------------------------------------------
# Fixture definitions: (filename, writer, note, write-fn)
# ---------------------------------------------------------------------------

FIXTURES = []


def add(name, writer, note, write_fn):
    FIXTURES.append((name, writer, note, write_fn))


# --- pyarrow ---------------------------------------------------------------

def pa_write(name, table, **kwargs):
    pq.write_table(table, os.path.join(OUT, name), **kwargs)


add("pyarrow_flat_v1_snappy.parquet", "pyarrow",
    "v1 pages, snappy, stats on, 2 row groups",
    lambda: pa_write("pyarrow_flat_v1_snappy.parquet", people_table(),
                     compression="snappy", data_page_version="1.0",
                     row_group_size=100))
add("pyarrow_flat_v2_snappy.parquet", "pyarrow",
    "v2 pages, snappy, stats on, 2 row groups",
    lambda: pa_write("pyarrow_flat_v2_snappy.parquet", people_table(),
                     compression="snappy", data_page_version="2.0",
                     row_group_size=100))
add("pyarrow_flat_v2_zstd.parquet", "pyarrow",
    "v2 pages, zstd",
    lambda: pa_write("pyarrow_flat_v2_zstd.parquet", people_table(),
                     compression="zstd", data_page_version="2.0"))
add("pyarrow_flat_v2_none_nostats.parquet", "pyarrow",
    "v2 pages, no compression, statistics off",
    lambda: pa_write("pyarrow_flat_v2_none_nostats.parquet", people_table(),
                     compression="none", data_page_version="2.0",
                     write_statistics=False))
add("pyarrow_dict.parquet", "pyarrow",
    "dictionary-encoded string column (with two columns of other types)",
    lambda: pa_write("pyarrow_dict.parquet",
                     pa.table({
                         "cat": pa.array([f"cat_{i % 5}" for i in range(ROWS)], type=pa.dictionary(pa.int32(), pa.string())),
                         "id": pa.array(range(ROWS)),
                         "ratio": pa.array([i / 3 for i in range(ROWS)]),
                     }),
                     compression="snappy"))
add("pyarrow_nested.parquet", "pyarrow",
    "struct + list + map columns",
    lambda: pa_write("pyarrow_nested.parquet", nested_table(),
                     compression="snappy", data_page_version="2.0"))
add("pyarrow_decimal_ts.parquet", "pyarrow",
    "decimal(9,2), timestamp[us], date32",
    lambda: pa_write("pyarrow_decimal_ts.parquet", decimal_ts_table(),
                     compression="snappy"))
add("pyarrow_empty.parquet", "pyarrow",
    "zero rows, three columns",
    lambda: pa_write("pyarrow_empty.parquet",
                     people_table().slice(0, 0), compression="snappy"))
add("pyarrow_single_col.parquet", "pyarrow",
    "one int64 column only",
    lambda: pa_write("pyarrow_single_col.parquet",
                     pa.table({"n": pa.array(range(50), type=pa.int64())}),
                     compression="snappy"))
add("pyarrow_wide.parquet", "pyarrow",
    "24 columns; stresses the walk's field loop",
    lambda: pa_write("pyarrow_wide.parquet", wide_table(24), compression="snappy"))
add("pyarrow_evolved.parquet", "pyarrow",
    "schema-evolution shape: base columns plus an added one",
    lambda: pa_write("pyarrow_evolved.parquet", evolved_table(), compression="snappy"))
add("pyarrow_unused_categories.parquet", "pyarrow",
    "dictionary column using 2 of its 5 categories",
    lambda: pa_write("pyarrow_unused_categories.parquet",
                     pa.table({"size": sizes_dictionary([1, 2])}), compression="snappy"))
add("pyarrow_small_last_row_group.parquet", "pyarrow",
    "5-category dictionary column; the second of 2 row groups holds 2 rows",
    lambda: pa_write("pyarrow_small_last_row_group.parquet",
                     pa.table({
                         "id": pa.array(range(1002)),
                         "size": sizes_dictionary([i % 5 for i in range(1002)]),
                     }),
                     compression="snappy", row_group_size=1000))

if pd is not None:
    add("pandas_categorical.parquet", "pandas",
        "Categorical column using 2 of its 5 categories, pyarrow engine",
        lambda: pd.DataFrame({"size": pd.Categorical(["S", "M"], categories=SIZES)}).to_parquet(
            os.path.join(OUT, "pandas_categorical.parquet"), engine="pyarrow"))
else:
    print("  (pandas fixtures skipped)")

# --- duckdb ----------------------------------------------------------------

if duckdb is not None:
    def duck_write(name, query):
        con = duckdb.connect()
        try:
            con.execute(f"COPY ({query}) TO '{os.path.join(OUT, name)}' "
                        f"(FORMAT PARQUET, COMPRESSION 'snappy', ROW_GROUP_SIZE 50)")
        finally:
            con.close()

    add("duckdb_flat.parquet", "duckdb",
        "6 columns incl. dictionary-encoded strings, 3 row groups",
        lambda: duck_write(
            "duckdb_flat.parquet",
            "SELECT id::BIGINT AS id, 'person_' || CAST(id AS VARCHAR) AS name, "
            "id * 1.5 AS score, (id % 2 = 0) AS active, "
            "DATE '1990-01-15' + INTERVAL (id % 365) DAY AS birth, "
            "TIMESTAMP '2024-01-15 10:30:00' + INTERVAL (id % 28) DAY AS seen "
            "FROM range(150) AS t(id)"))
    add("duckdb_nested.parquet", "duckdb",
        "struct + list columns",
        lambda: duck_write(
            "duckdb_nested.parquet",
            "SELECT id::BIGINT AS id, "
            "struct_pack(city := 'city_' || CAST(id % 7 AS VARCHAR), zip := id % 1000) AS home, "
            "list_value(id, id + 1) AS nums FROM range(150) AS t(id)"))
    add("duckdb_decimal_ts.parquet", "duckdb",
        "decimal + timestamp columns",
        lambda: duck_write(
            "duckdb_decimal_ts.parquet",
            "SELECT id::BIGINT AS id, CAST(id AS DECIMAL(9,2)) + 0.25 AS amount, "
            "TIMESTAMP '2024-01-15 12:00:00' + INTERVAL (id % 28) DAY AS seen "
            "FROM range(150) AS t(id)"))
    add("duckdb_empty.parquet", "duckdb",
        "zero rows",
        lambda: duck_write(
            "duckdb_empty.parquet",
            "SELECT * FROM (SELECT 1::BIGINT AS id, 'x' AS name) WHERE false"))
    add("duckdb_enum.parquet", "duckdb",
        "ENUM column using 2 of its 4 values",
        lambda: duck_write(
            "duckdb_enum.parquet",
            "SELECT CAST(m AS ENUM('sad', 'ok', 'happy', 'ecstatic')) AS mood "
            "FROM (VALUES ('ok'), ('happy'), ('ok')) AS t(m)"))
else:
    print("  (duckdb fixtures skipped)")

# --- polars -----------------------------------------------------------------

if pl is not None:
    def polars_write(name, df):
        df.write_parquet(os.path.join(OUT, name), compression="snappy")

    add("polars_flat.parquet", "polars",
        "scalars + a categorical (dictionary) column",
        lambda: polars_write(
            "polars_flat.parquet",
            pl.DataFrame({
                "id": list(range(ROWS)),
                "name": [f"person_{i}" for i in range(ROWS)],
                "score": [i * 1.5 for i in range(ROWS)],
                "active": [i % 2 == 0 for i in range(ROWS)],
                "cat": pl.Series([f"cat_{i % 5}" for i in range(ROWS)], dtype=pl.Categorical),
            })))
    add("polars_nested.parquet", "polars",
        "struct + list columns",
        lambda: polars_write(
            "polars_nested.parquet",
            pl.DataFrame({"id": list(range(ROWS))}).with_columns(
                pl.struct(
                    pl.lit([f"city_{i % 7}" for i in range(ROWS)]).alias("city"),
                    pl.lit([i % 1000 for i in range(ROWS)]).alias("zip"),
                ).alias("home"),
                pl.Series("nums", [[i, i + 1] for i in range(ROWS)], dtype=pl.List(pl.Int64)),
            )))
    add("polars_enum.parquet", "polars",
        "Enum column using 2 of its 4 values",
        lambda: polars_write(
            "polars_enum.parquet",
            pl.DataFrame({
                "mood": pl.Series(["ok", "happy"], dtype=pl.Enum(["sad", "ok", "happy", "ecstatic"])),
            })))
else:
    print("  (polars fixtures skipped)")

# --- fastparquet -------------------------------------------------------------

if fp is not None:
    def fp_write(name, table):
        try:
            import pandas as pd
        except ImportError as e:
            print(f"  (fastparquet needs pandas to write; skipping: {e})")
            return
        # fastparquet's write() takes a pandas frame (it reads
        # `data.columns.dtype` off it), not a pyarrow table; and pyarrow's
        # date32 columns become pandas object dtype, which fastparquet cannot
        # infer — so date columns are carried as datetime64 instead.
        n = table.num_rows
        df = pd.DataFrame({
            "id": [i for i in range(n)],
            "name": [f"person_{i}" for i in range(n)],
            "score": [i * 1.5 for i in range(n)],
            "active": [i % 2 == 0 for i in range(n)],
            "birth": pd.to_datetime([f"1990-{1 + i % 12:02d}-15" for i in range(n)]),
        })
        fp.write(os.path.join(OUT, name), df, write_index=False)

    add("fastparquet_flat.parquet", "fastparquet",
        "plain scalar columns (object/utf8, int, float, bool)",
        lambda: fp_write("fastparquet_flat.parquet", people_table()))
    add("fastparquet_categorical.parquet", "fastparquet",
        "Categorical column using 2 of its 5 categories",
        lambda: fp.write(os.path.join(OUT, "fastparquet_categorical.parquet"),
                         pd.DataFrame({"size": pd.Categorical(["S", "M"], categories=SIZES)}),
                         write_index=False))
else:
    print("  (fastparquet fixtures skipped)")


# ---------------------------------------------------------------------------
# Generate, then verify every file against the pyarrow oracle.
# ---------------------------------------------------------------------------

def main():
    os.makedirs(OUT, exist_ok=True)
    for existing in os.listdir(OUT):
        if existing.endswith(".parquet"):
            os.remove(os.path.join(OUT, existing))

    manifest = []
    for name, writer, note, write_fn in FIXTURES:
        path = os.path.join(OUT, name)
        write_fn()
        # Record observed row and column counts using PyArrow.
        tab = pq.read_table(path)
        manifest.append({
            "file": name,
            "rows": tab.num_rows,
            "columns": tab.num_columns,
            "writer": writer,
            "note": note,
        })
        print(f"  {name:42s} {writer:12s} {tab.num_rows:4d} rows x {tab.num_columns:2d} cols  ({note})")

    with open(os.path.join(OUT, "manifest.json"), "w", encoding="utf-8") as f:
        json.dump(manifest, f, indent=2)
        f.write("\n")
    print(f"wrote {len(manifest)} fixtures and manifest.json to {OUT}")


if __name__ == "__main__":
    main()
