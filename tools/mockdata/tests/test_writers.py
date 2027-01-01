from __future__ import annotations

import json

import pyarrow as pa
import pyarrow.csv as pa_csv
import pyarrow.parquet as pq
import pytest

from mockdata import DataGenerator, RunRequest, WriterOptions, get_schema, get_writer, plan
from mockdata.writers import WRITERS, XLSX_MAX_ROWS

ROWS = 200


def batches(schema_name: str = "customers", rows: int = ROWS):
    generator = DataGenerator(spec=get_schema(schema_name), rows=rows, batch_rows=64)
    return generator.schema, generator.batches()


def read_back(path, format_name: str, delimiter: str | None = None) -> tuple[int, int]:
    if format_name in ("csv", "tsv", "txt"):
        table = pa_csv.read_csv(
            str(path), parse_options=pa_csv.ParseOptions(delimiter=delimiter)
        )
        return table.num_rows, table.num_columns
    if format_name == "parquet":
        table = pq.read_table(str(path))
        return table.num_rows, table.num_columns
    if format_name == "jsonl":
        records = [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines() if line]
        return len(records), len(records[0])
    if format_name == "json":
        records = json.loads(path.read_text(encoding="utf-8"))
        return len(records), len(records[0])
    if format_name == "excel":
        openpyxl = pytest.importorskip("openpyxl")
        book = openpyxl.load_workbook(str(path), read_only=True)
        sheet = book["data"]
        return sheet.max_row - 1, sheet.max_column
    raise AssertionError(f"no reader for {format_name}")


@pytest.mark.parametrize("format_name", WRITERS.names())
def test_writer_round_trips_row_and_column_counts(tmp_path, format_name):
    writer = get_writer(format_name)
    schema, stream = batches()
    written = writer.write(tmp_path / "fixture", schema, stream, WriterOptions())
    assert len(written) == 1
    assert written[0].rows == ROWS
    assert written[0].path.name == f"fixture{writer.extension}"
    rows, columns = read_back(written[0].path, format_name, getattr(writer, "delimiter", None))
    assert rows == ROWS
    assert columns == len(schema)


@pytest.mark.parametrize("format_name", ["json", "jsonl", "parquet"])
def test_nested_columns_survive_the_formats_that_support_them(tmp_path, format_name):
    schema, stream = batches("nested", rows=50)
    written = get_writer(format_name).write(tmp_path / "nested", schema, stream, WriterOptions())
    rows, columns = read_back(written[0].path, format_name)
    assert rows == 50 and columns == len(schema)


def test_nested_schema_is_planned_as_a_skip_for_flat_formats(tmp_path):
    request = RunRequest(schemas=["nested"], rows=10, formats=["csv"], output_root=tmp_path)
    (item,) = plan(request)
    assert "declares formats" in item.skipped_reason


def test_parquet_honours_the_codec(tmp_path):
    schema, stream = batches(rows=50)
    get_writer("parquet").write(
        tmp_path / "z", schema, stream, WriterOptions(codec="zstd", row_group_size=16)
    )
    metadata = pq.ParquetFile(str(tmp_path / "z.parquet")).metadata
    assert metadata.row_group(0).column(0).compression == "ZSTD"
    assert metadata.num_row_groups > 1


def test_parquet_accepts_no_compression(tmp_path):
    schema, stream = batches(rows=20)
    get_writer("parquet").write(tmp_path / "n", schema, stream, WriterOptions(codec="none"))
    metadata = pq.ParquetFile(str(tmp_path / "n.parquet")).metadata
    assert metadata.row_group(0).column(0).compression == "UNCOMPRESSED"


@pytest.mark.parametrize("codec", ["gzip", "zstd"])
def test_text_formats_can_be_stream_compressed(tmp_path, codec):
    schema, stream = batches(rows=50)
    written = get_writer("csv").write(
        tmp_path / "c", schema, stream, WriterOptions(compress=codec)
    )
    path = written[0].path
    assert path.suffix in (".gz", ".zst")
    with pa.CompressedInputStream(pa.OSFile(str(path), "rb"), codec) as handle:
        assert pa_csv.read_csv(handle).num_rows == 50


def test_excel_caps_at_the_sheet_limit_and_says_so(tmp_path):
    writer = get_writer("excel")
    writer.max_rows = 5
    schema, stream = batches(rows=12)
    written = writer.write(tmp_path / "capped", schema, stream, WriterOptions(excel_overflow="cap"))
    assert len(written) == 1
    assert written[0].rows == 5
    assert "truncated" in written[0].note
    assert read_back(written[0].path, "excel")[0] == 5


def test_excel_shards_when_asked(tmp_path):
    writer = get_writer("excel")
    writer.max_rows = 5
    schema, stream = batches(rows=12)
    written = writer.write(tmp_path / "sharded", schema, stream, WriterOptions(excel_overflow="shard"))
    assert [f.rows for f in written] == [5, 5, 2]
    assert [f.path.name for f in written] == [
        "sharded.part01.xlsx",
        "sharded.part02.xlsx",
        "sharded.part03.xlsx",
    ]
    assert sum(read_back(f.path, "excel")[0] for f in written) == 12


def test_excel_is_planned_as_a_skip_past_its_limit(tmp_path):
    request = RunRequest(
        schemas=["events"],
        rows=XLSX_MAX_ROWS,
        formats=["excel"],
        output_root=tmp_path,
        options=WriterOptions(excel_overflow="skip"),
    )
    (item,) = plan(request)
    assert "exceeds the excel limit" in item.skipped_reason


def test_delimiters_differ_between_the_delimited_formats(tmp_path):
    schema, stream = batches(rows=5)
    get_writer("txt").write(tmp_path / "t", schema, stream, WriterOptions())
    header = (tmp_path / "t.txt").read_text(encoding="utf-8").splitlines()[0]
    assert "|" in header and "," not in header


def test_adversarial_text_survives_a_csv_round_trip(tmp_path):
    generator = DataGenerator(spec=get_schema("text_edge"), rows=300)
    original = generator.table()
    written = get_writer("csv").write(
        tmp_path / "edge", generator.schema, generator.batches(), WriterOptions()
    )
    reread = pa_csv.read_csv(str(written[0].path))
    assert reread.num_rows == 300
    assert reread.column("tricky_text").to_pylist() == original.column("tricky_text").to_pylist()


def test_unknown_format_names_the_known_ones():
    from mockdata.writers import resolve_formats

    with pytest.raises(KeyError, match="parquet"):
        resolve_formats(["nope"])


def test_non_ascii_text_is_written_as_utf8_not_escaped(tmp_path, monkeypatch):
    from mockdata import writers as writers_module

    monkeypatch.setattr(writers_module, "_HAVE_ORJSON", False)
    written = get_writer("jsonl").write(
        tmp_path / "edge", *batches("text_edge", rows=60), WriterOptions()
    )
    raw = written[0].path.read_bytes()
    assert "مرحبا بالعالم".encode() in raw
    assert b"\\u0645" not in raw


@pytest.mark.parametrize("schema_name", ["customers", "text_edge", "financials"])
def test_stdlib_json_fallback_matches_orjson(tmp_path, monkeypatch, schema_name):
    pytest.importorskip("orjson")
    from mockdata import writers as writers_module

    fast = get_writer("jsonl").write(tmp_path / "a", *batches(schema_name, rows=40), WriterOptions())
    monkeypatch.setattr(writers_module, "_HAVE_ORJSON", False)
    slow = get_writer("jsonl").write(tmp_path / "b", *batches(schema_name, rows=40), WriterOptions())
    assert fast[0].path.read_bytes() == slow[0].path.read_bytes()


def test_decimals_reach_parquet_as_decimals_not_as_floats(tmp_path):
    schema, stream = batches("financials", rows=50)
    get_writer("parquet").write(tmp_path / "fin", schema, stream, WriterOptions())
    file = pq.ParquetFile(str(tmp_path / "fin.parquet"))
    physical = {
        field.name: file.schema.column(i).physical_type
        for i, field in enumerate(file.schema_arrow)
        if pa.types.is_decimal(field.type)
    }
    assert physical == {
        "amount": "INT64",
        "unit_price": "FIXED_LEN_BYTE_ARRAY",
        "tax_rate": "INT32",
        "adjustment": "INT64",
    }


def test_decimal_values_survive_parquet_exactly(tmp_path):
    generator = DataGenerator(spec=get_schema("financials"), rows=200)
    original = generator.table()
    get_writer("parquet").write(
        tmp_path / "fin", generator.schema, generator.batches(), WriterOptions()
    )
    reread = pq.read_table(str(tmp_path / "fin.parquet"))
    assert reread.equals(original)


def test_decimal_values_survive_csv_and_jsonl_as_exact_text(tmp_path):
    from decimal import Decimal

    generator = DataGenerator(spec=get_schema("financials"), rows=50)
    expected = [
        None if v is None else str(v) for v in generator.table().column("unit_price").to_pylist()
    ]

    get_writer("jsonl").write(
        tmp_path / "fin", generator.schema, generator.batches(), WriterOptions()
    )
    records = [
        json.loads(line)
        for line in (tmp_path / "fin.jsonl").read_text(encoding="utf-8").splitlines()
        if line
    ]
    assert [record["unit_price"] for record in records] == expected
    assert all(Decimal(record["unit_price"]) is not None for record in records)

    generator = DataGenerator(spec=get_schema("financials"), rows=50)
    get_writer("csv").write(tmp_path / "fin", generator.schema, generator.batches(), WriterOptions())
    text = (tmp_path / "fin.csv").read_text(encoding="utf-8").splitlines()
    at = [h.strip('"') for h in text[0].split(",")].index("unit_price")
    assert [row.split(",")[at] for row in text[1:]] == expected


def test_json_default_serialises_bytes_as_hex():
    from mockdata.writers import _json_default

    assert _json_default(b"\x00\xff") == "00ff"


def test_json_default_rejects_unknown_types():
    from mockdata.writers import _json_default

    with pytest.raises(TypeError, match="cannot serialise"):
        _json_default(object())
