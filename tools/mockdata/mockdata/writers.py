from __future__ import annotations

import json
from dataclasses import dataclass
from datetime import date, datetime, time
from decimal import Decimal
from pathlib import Path
from typing import ClassVar, Iterable

import pyarrow as pa
import pyarrow.csv as pa_csv
import pyarrow.parquet as pq

from .registry import Registry

try:
    import orjson

    _HAVE_ORJSON = True
except ModuleNotFoundError:  # pragma: no cover - depends on the optional extra
    _HAVE_ORJSON = False

WRITERS: Registry = Registry("writer")

XLSX_MAX_ROWS = 1_048_576
FIXED_CREATED = datetime(2026, 1, 1)

COMPRESSION_SUFFIX = {"gzip": ".gz", "zstd": ".zst"}


@dataclass(frozen=True)
class WriterOptions:
    codec: str = "snappy"
    row_group_size: int = 128 * 1024
    compress: str | None = None
    excel_overflow: str = "cap"


@dataclass
class WrittenFile:
    path: Path
    rows: int
    note: str = ""


class Writer:
    name: ClassVar[str] = ""
    extension: ClassVar[str] = ""
    supports_nested: ClassVar[bool] = False
    supports_compression: ClassVar[bool] = False
    max_rows: ClassVar[int | None] = None
    description: ClassVar[str] = ""

    def target(self, stem: Path, options: WriterOptions) -> Path:
        suffix = ""
        if self.supports_compression and options.compress:
            suffix = COMPRESSION_SUFFIX[options.compress]
        return stem.with_name(stem.name + self.extension + suffix)

    def write(
        self,
        stem: Path,
        schema: pa.Schema,
        batches: Iterable[pa.RecordBatch],
        options: WriterOptions,
    ) -> list[WrittenFile]:
        raise NotImplementedError

    def _sink(self, path: Path, options: WriterOptions):
        if self.supports_compression and options.compress:
            return pa.CompressedOutputStream(str(path), options.compress)
        return pa.OSFile(str(path), "wb")


class _DelimitedWriter(Writer):
    delimiter: ClassVar[str] = ","
    supports_compression: ClassVar[bool] = True

    def write(self, stem, schema, batches, options):
        path = self.target(stem, options)
        rows = 0
        write_options = pa_csv.WriteOptions(
            include_header=True, delimiter=self.delimiter, quoting_style="needed"
        )
        with self._sink(path, options) as sink:
            with pa_csv.CSVWriter(sink, schema, write_options=write_options) as writer:
                for batch in batches:
                    writer.write_batch(batch)
                    rows += batch.num_rows
        return [WrittenFile(path, rows)]


@WRITERS.register("csv")
class CsvWriter(_DelimitedWriter):
    name = "csv"
    extension = ".csv"
    delimiter = ","
    description = "Comma-separated, RFC 4180 quoting, header row."


@WRITERS.register("tsv")
class TsvWriter(_DelimitedWriter):
    name = "tsv"
    extension = ".tsv"
    delimiter = "\t"
    description = "Tab-separated, header row."


@WRITERS.register("txt")
class TxtWriter(_DelimitedWriter):
    name = "txt"
    extension = ".txt"
    delimiter = "|"
    description = (
        "Pipe-delimited text. Iqleb treats .txt as delimited text with a "
        "sniffed or overridden delimiter; a non-comma delimiter is what makes "
        "this file worth having next to the CSV."
    )


ROW_WINDOW = 8_192


def _windows(batch: pa.RecordBatch) -> Iterable[pa.RecordBatch]:
    for offset in range(0, batch.num_rows, ROW_WINDOW):
        yield batch.slice(offset, ROW_WINDOW)


def _json_default(value):
    if isinstance(value, (datetime, date, time)):
        return value.isoformat()
    if isinstance(value, bytes):
        return value.hex()
    if isinstance(value, Decimal):
        return str(value)
    raise TypeError(f"cannot serialise {type(value).__name__} to JSON")


def _encode_records(records: list[dict]) -> list[bytes]:
    if _HAVE_ORJSON:
        return [orjson.dumps(record, default=_json_default) for record in records]
    return [
        json.dumps(record, default=_json_default, ensure_ascii=False, separators=(",", ":")).encode()
        for record in records
    ]


@WRITERS.register("jsonl")
class JsonlWriter(Writer):
    name = "jsonl"
    extension = ".jsonl"
    supports_nested = True
    supports_compression = True
    description = "One JSON object per line (NDJSON), UTF-8, no trailing comma."

    def write(self, stem, schema, batches, options):
        path = self.target(stem, options)
        rows = 0
        with self._sink(path, options) as sink:
            for batch in batches:
                for window in _windows(batch):
                    sink.write(b"\n".join(_encode_records(window.to_pylist())) + b"\n")
                rows += batch.num_rows
        return [WrittenFile(path, rows)]


@WRITERS.register("json")
class JsonWriter(Writer):
    name = "json"
    extension = ".json"
    supports_nested = True
    supports_compression = True
    description = "A single JSON array of objects, streamed — never materialised in memory."

    def write(self, stem, schema, batches, options):
        path = self.target(stem, options)
        rows = 0
        with self._sink(path, options) as sink:
            sink.write(b"[\n")
            first = True
            for batch in batches:
                for window in _windows(batch):
                    lines = _encode_records(window.to_pylist())
                    if not lines:
                        continue
                    sink.write((b"" if first else b",\n") + b",\n".join(lines))
                    first = False
                rows += batch.num_rows
            sink.write(b"\n]\n")
        return [WrittenFile(path, rows)]


@WRITERS.register("parquet")
class ParquetWriter(Writer):
    name = "parquet"
    extension = ".parquet"
    supports_nested = True
    description = "Apache Parquet, one row group per --row-group-size rows."

    def write(self, stem, schema, batches, options):
        path = self.target(stem, options)
        codec = None if options.codec == "none" else options.codec
        rows = 0
        with pq.ParquetWriter(
            str(path), schema, compression=codec, store_decimal_as_integer=True
        ) as writer:
            for batch in batches:
                writer.write_batch(batch, row_group_size=options.row_group_size)
                rows += batch.num_rows
        return [WrittenFile(path, rows, note=f"codec={options.codec}")]


@WRITERS.register("excel")
class ExcelWriter(Writer):
    name = "excel"
    extension = ".xlsx"
    max_rows = XLSX_MAX_ROWS - 1
    description = "Excel .xlsx, one sheet, typed cells, dates formatted as dates."

    def write(self, stem, schema, batches, options):
        import xlsxwriter

        limit = self.max_rows
        assert limit is not None
        shard = options.excel_overflow == "shard"

        written: list[WrittenFile] = []
        row_in_file = 0
        part = 1

        def open_part() -> tuple[object, object, Path]:
            path = self._part_path(stem, part) if shard else self.target(stem, options)
            book = xlsxwriter.Workbook(str(path), {"constant_memory": True, "remove_timezone": True})
            book.set_properties({"created": FIXED_CREATED})
            work = book.add_worksheet("data")
            date_format = book.add_format({"num_format": "yyyy-mm-dd"})
            stamp_format = book.add_format({"num_format": "yyyy-mm-dd hh:mm:ss"})
            for index, field in enumerate(schema):
                if pa.types.is_timestamp(field.type):
                    work.set_column(index, index, 20, stamp_format)
                elif pa.types.is_date(field.type):
                    work.set_column(index, index, 12, date_format)
            work.write_row(0, 0, schema.names)
            return book, work, path

        workbook, sheet, path = open_part()
        for batch in batches:
            offset = 0
            while offset < batch.num_rows:
                room = limit - row_in_file
                if room <= 0:
                    if not shard:
                        written.append(
                            WrittenFile(
                                path,
                                row_in_file,
                                note=(
                                    f"truncated at Excel's {XLSX_MAX_ROWS:,}-row sheet limit "
                                    "(header included)"
                                ),
                            )
                        )
                        workbook.close()
                        return written
                    written.append(WrittenFile(path, row_in_file, note=f"shard {part}"))
                    workbook.close()
                    part += 1
                    row_in_file = 0
                    workbook, sheet, path = open_part()
                    continue
                take = min(room, batch.num_rows - offset)
                for window in _windows(batch.slice(offset, take)):
                    for values in window.to_pylist():
                        row_in_file += 1
                        sheet.write_row(row_in_file, 0, [values[name] for name in schema.names])
                offset += take
        workbook.close()
        note = f"shard {part}" if shard and part > 1 else ""
        written.append(WrittenFile(path, row_in_file, note=note))
        return written

    def _part_path(self, stem: Path, part: int) -> Path:
        return stem.with_name(f"{stem.name}.part{part:02d}{self.extension}")


def get_writer(name: str) -> Writer:
    return WRITERS[name]()


def all_writer_names() -> list[str]:
    return WRITERS.names()


def resolve_formats(requested: Iterable[str]) -> list[str]:
    names = list(requested)
    if not names or "all" in names:
        return all_writer_names()
    for name in names:
        if name not in WRITERS:
            raise KeyError(f"unknown format {name!r}; known: {', '.join(all_writer_names())}, all")
    return names
