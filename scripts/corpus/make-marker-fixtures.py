import datetime as dt
import decimal
import pathlib
import shutil
import subprocess
import sys
import tempfile
import uuid

import openpyxl
import pandas as pd
import pyarrow as pa
import pyarrow.orc as orc
import pyarrow.parquet as pq
import pyreadstat
from openpyxl.cell.rich_text import CellRichText, TextBlock
from openpyxl.cell.text import InlineFont

OUT = pathlib.Path(__file__).resolve().parent / "fixtures"
LONG = 9007199254740993
STAMP = dt.datetime(2024, 2, 29, 12, 34, 56, 789012)
DAY = dt.date(2024, 2, 29)


def arrow_columns():
    two = lambda first, kind: pa.array([first, None], kind)
    return {
        "long": two(LONG, pa.int64()),
        "unsigned": two(18446744073709551615, pa.uint64()),
        "small": two(-128, pa.int8()),
        "single": two(0.1, pa.float32()),
        "half": pa.array([1.5, None], pa.float32()).cast(pa.float16()),
        "nan": two(float("nan"), pa.float64()),
        "inf": two(float("-inf"), pa.float64()),
        "flag": two(False, pa.bool_()),
        "amount": two(decimal.Decimal("-1.50"), pa.decimal128(10, 2)),
        "huge": two(decimal.Decimal("12345678901234567890123456789012345678901.5"), pa.decimal256(50, 1)),
        "day": two(DAY, pa.date32()),
        "clock": two(dt.time(23, 59, 59, 5), pa.time64("us")),
        "naive": two(STAMP, pa.timestamp("us")),
        "zoned": pa.array([STAMP, None], pa.timestamp("us", tz="Europe/Paris")),
        "nanos": two(1709210096789012345, pa.timestamp("ns")),
        "seconds": two(1709210096, pa.timestamp("s")),
        "text": two("عربي 🙂", pa.string()),
        "spaces": two("  007  ", pa.large_string()),
        "empty": pa.array(["", None], pa.string()),
        "raw": two(b"\x00\xff", pa.binary()),
        "fixed": two(b"\x00\xff", pa.binary(2)),
        "list": two([1, None, 3], pa.list_(pa.int64())),
        "nested": two({"a": "b", "n": None}, pa.struct([("a", pa.string()), ("n", pa.int64())])),
        "map": two([("k", 3)], pa.map_(pa.string(), pa.int64())),
        "nothing": pa.nulls(2),
    }


def columnar():
    base = arrow_columns()
    ipc = dict(base)
    ipc["category"] = pa.array(["blue", None]).dictionary_encode()
    ipc["elapsed"] = pa.array([90061000001, None], pa.duration("us"))
    ipc["interval"] = pa.array([(1, 2, 3000), None], pa.month_day_nano_interval())
    ipc["view"] = pa.array(["a view of a longer text", None], pa.string_view())
    ipc["triple"] = pa.array([[1, 2, 3], None], pa.list_(pa.int64(), 3))
    ipc["choice"] = pa.UnionArray.from_dense(pa.array([0, 1], pa.int8()), pa.array([0, 0], pa.int32()), [pa.array([5]), pa.array(["five"])], ["i", "s"])
    ipc["identifier"] = pa.ExtensionArray.from_storage(pa.uuid(), pa.array([uuid.UUID(int=1).bytes, None], pa.binary(16)))
    ipc["document"] = pa.ExtensionArray.from_storage(pa.json_(), pa.array(['{"a": [1]}', None], pa.string()))
    union = pa.table({"choice": ipc.pop("choice")})
    with pa.ipc.new_file(OUT / "marker-union.arrow", union.schema) as sink:
        sink.write_table(union)
    table = pa.table(ipc)
    note = table.schema.field("long").with_metadata({"unit": "metre"})
    table = table.cast(table.schema.set(0, note)).replace_schema_metadata({"made-by": "marker"})
    with pa.ipc.new_file(OUT / "marker.arrow", table.schema) as sink:
        sink.write_table(table, max_chunksize=1)
    with pa.ipc.new_stream(OUT / "marker-stream.arrow", table.schema) as sink:
        sink.write_table(table, max_chunksize=1)
    parquet = dict(base)
    parquet["category"] = ipc["category"]
    parquet["identifier"] = ipc["identifier"]
    parquet["document"] = ipc["document"]
    parquet["elapsed"] = ipc["elapsed"]
    parquet["triple"] = ipc["triple"]
    pq.write_table(pa.table(parquet), OUT / "marker.parquet", row_group_size=1, compression="zstd")
    pq.write_table(
        pa.table({"int96": pa.array([STAMP, None], pa.timestamp("us"))}),
        OUT / "marker-int96.parquet",
        use_deprecated_int96_timestamps=True,
    )
    orc_columns = {name: base[name] for name in ["long", "flag", "amount", "day", "naive", "zoned", "nanos", "text", "empty", "raw", "list", "nested", "map"]}
    orc_columns["small"] = base["small"]
    orc_columns["single"] = base["single"]
    orc_columns["nan"] = base["nan"]
    orc.write_table(pa.table(orc_columns), OUT / "marker.orc", compression="zlib", batch_size=1)


def statistics():
    frame = pd.DataFrame(
        {
            "count": pd.array([2147483620, -127], dtype="int32"),
            "ratio": [0.1, float("nan")],
            "single": pd.array([0.1, 2.5], dtype="float32"),
            "name": ["  عربي  ", ""],
            "long_text": ["é" * 3000, "x"],
            "day": [dt.datetime(2024, 2, 29), dt.datetime(1959, 12, 31)],
            "moment": [dt.datetime(2024, 2, 29, 12, 34, 56, 789000), dt.datetime(1960, 1, 1)],
            "grade": pd.Categorical(["low", "high"], categories=["low", "high"], ordered=True),
        }
    )
    frame.to_stata(
        OUT / "marker.dta",
        write_index=False,
        version=118,
        convert_dates={"day": "td", "moment": "tc"},
        convert_strl=["long_text"],
        variable_labels={"count": "How many"},
        data_label="Marker data",
        time_stamp=dt.datetime(2024, 1, 1),
    )
    xpt = pd.DataFrame(
        {
            "NUMBER": [-0.1, float("nan")],
            "BIG": [9007199254740992.0, 0.0],
            "TEXT": ["  lead trail  ", ""],
            "WIDE": ["y" * 200, "x"],
            "DAY": [dt.date(2024, 2, 29), dt.date(1959, 12, 31)],
            "MOMENT": [dt.datetime(2024, 2, 29, 12, 34, 56), dt.datetime(1960, 1, 1)],
            "CLOCK": [dt.time(23, 59, 59), dt.time(0, 0, 0)],
        }
    )
    pyreadstat.write_xport(
        xpt,
        str(OUT / "marker.xpt"),
        table_name="MARKER",
        file_label="Marker file",
        column_labels=["A number", "Big", "Text", "Wide", "Day", "Moment", "Clock"],
        file_format_version=5,
    )


def workbook():
    book = openpyxl.Workbook()
    sheet = book.active
    sheet.title = "Marker"
    sheet.append(["shared", "rich", "boolean", "percent", "currency", "date", "time", "formula", "failed", "merged", "covered", "padded", "long", "linked", "lines"])
    sheet["A2"] = "shared text"
    sheet["B2"] = CellRichText(["10", TextBlock(InlineFont(vertAlign="superscript"), "3")])
    sheet["C2"] = True
    sheet["D2"] = 0.5
    sheet["D2"].number_format = "0%"
    sheet["E2"] = 1200
    sheet["E2"].number_format = '"$"#,##0'
    sheet["F2"] = DAY
    sheet["F2"].number_format = "dd/mm/yy"
    sheet["G2"] = dt.time(12, 0)
    sheet["G2"].number_format = "hh:mm"
    sheet["H2"] = "=1+2"
    sheet["I2"] = "=1/0"
    sheet["J2"] = "across"
    sheet.merge_cells("J2:K2")
    sheet["L2"] = 123
    sheet["L2"].number_format = "00000"
    sheet["M2"] = 9007199254740992
    sheet["N2"] = "site"
    sheet["N2"].hyperlink = "https://example.com"
    sheet["O2"] = "one\ntwo"
    sheet["A3"] = "hidden row"
    sheet.row_dimensions[3].hidden = True
    sheet["A4"] = "Total"
    sheet["D4"] = 0.5
    sheet["D4"].number_format = "0%"
    book.create_sheet("Second")["A1"] = "other sheet"
    with tempfile.TemporaryDirectory() as work:
        work = pathlib.Path(work)
        book.save(work / "source.xlsx")
        profile = f"-env:UserInstallation=file://{work}/profile"
        subprocess.run(["soffice", profile, "--headless", "--convert-to", "xls:MS Excel 97", "--outdir", str(work / "out"), str(work / "source.xlsx")], check=True, stdin=subprocess.DEVNULL)
        shutil.copy(work / "out" / "source.xls", OUT / "marker.xls")


def geodata():
    features = """{"type":"FeatureCollection","features":[
{"type":"Feature","id":1,"properties":{"name":"عربي","zeros":"007","count":9007199254740993,"ratio":0.1,"day":"2024-02-29","moment":"2024-02-29T12:34:56.789","flag":true,"note":null},"geometry":{"type":"Point","coordinates":[2.5,1.5,3]}},
{"type":"Feature","id":2,"properties":{"name":"hole","zeros":"","count":-1,"ratio":-2.5,"day":"1959-12-31","moment":"1960-01-01T00:00:00","flag":false,"note":""},"geometry":{"type":"Point","coordinates":[4,0,0]}}]}"""
    with tempfile.TemporaryDirectory() as work:
        work = pathlib.Path(work)
        (work / "in.geojson").write_text(features, encoding="utf-8")
        run = lambda *args: subprocess.run(["ogr2ogr", *args], check=True, stdin=subprocess.DEVNULL)
        run("-f", "GPKG", str(work / "marker.gpkg"), str(work / "in.geojson"), "-nln", "points", "-a_srs", "EPSG:4326", "-mapFieldType", "DateTime=DateTime")
        shutil.copy(work / "marker.gpkg", OUT / "marker.gpkg")
        lines = '{"type":"FeatureCollection","features":[{"type":"Feature","properties":{"label":"path"},"geometry":{"type":"LineString","coordinates":[[0,0],[1,1]]}}]}'
        (work / "lines.geojson").write_text(lines, encoding="utf-8")
        run("-update", "-f", "GPKG", str(OUT / "marker.gpkg"), str(work / "lines.geojson"), "-nln", "lines")
        folder = work / "shp"
        folder.mkdir()
        run("-f", "ESRI Shapefile", str(folder / "marker.shp"), str(work / "in.geojson"), "-lco", "ENCODING=UTF-8", "-a_srs", "EPSG:4326")
        for part in sorted(folder.iterdir()):
            shutil.copy(part, OUT / part.name)


if __name__ == "__main__":
    OUT.mkdir(exist_ok=True)
    for part in sys.argv[1:] or ["columnar", "statistics", "workbook", "geodata"]:
        {"columnar": columnar, "statistics": statistics, "workbook": workbook, "geodata": geodata}[part]()
