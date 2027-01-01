import argparse
import csv
import datetime as dt
import decimal
import io
import json
import math
import pathlib
import re
import sqlite3
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET

import bson
import cbor2
import duckdb
import fastavro
import msgpack
import openpyxl
import pandas as pd
import pyarrow as pa
import pyarrow.ipc
import pyarrow.orc
import pyarrow.parquet as pq
import pyreadstat
import shapefile

def truncated_to_milliseconds(want, got):
    return want is not None and got == want.replace(microsecond=want.microsecond // 1000 * 1000)


KNOWN = {("bson", "moment"): (7091, truncated_to_milliseconds)}

TEXT = [
    "plain", "00123", "  both  ", "=1+1", "@cmd", "-5", "a,b;c|d\te", 'say "hi"', "one\ntwo", "cr\r\nlf",
    "lone\rcr", "_x000D_", "_x0041_ kept", "<a>&amp;</a>", "مُحَمَّدٌ ١٢٣ 🙂", "\u200frtl\u200e mark",
    "nbsp\u00a0x", "bom\ufeffx", "null", "NULL", "true", "1E5", "2024-01-01", "", None, "x" * 1000,
    "a\\b\\n", "'quoted'", "sep\u2028line",
]
COUNT = len(TEXT)


def cycle(values):
    return [values[i % len(values)] for i in range(COUNT)]


SOURCE = {
    "text": pa.array(TEXT, pa.string()),
    "long": pa.array(cycle([9007199254740993, -9223372036854775808, 9223372036854775807, 0, None]), pa.int64()),
    "real": pa.array(cycle([0.1, -0.0, 1e300, 5e-324, 1 / 3, 123456789012345678.0, None]), pa.float64()),
    "flag": pa.array(cycle([True, False, None]), pa.bool_()),
    "day": pa.array(cycle([dt.date(1900, 3, 1), dt.date(1970, 1, 1), dt.date(9999, 12, 31), dt.date(2024, 2, 29), None]), pa.date32()),
    "moment": pa.array(cycle([dt.datetime(2024, 2, 29, 23, 59, 59, 999999), dt.datetime(1969, 12, 31, 23, 59, 59, 1000), dt.datetime(2000, 1, 1), None]), pa.timestamp("us")),
    "money": pa.array(cycle([decimal.Decimal("-1.50"), decimal.Decimal("12345678901234567.89"), decimal.Decimal("0.00"), None]), pa.decimal128(20, 2)),
}

ROWS = [
    {"id": 1, "big": 9007199254740993, "text": "00123", "real": 0.1, "flag": True, "day": "2024-02-29", "at": "2024-02-29T12:34:56.789012", "money": "-1.50"},
    {"id": 2, "big": -9223372036854775808, "text": 'a,b "q"\nline', "real": -2.5e-10, "flag": False, "day": "1899-12-31", "at": "1969-12-31T23:59:59.500000", "money": "123456.78"},
    {"id": 3, "big": None, "text": "عربي 🙂", "real": None, "flag": None, "day": None, "at": None, "money": None},
    {"id": 4, "big": 0, "text": "", "real": 1e300, "flag": True, "day": "9999-12-31", "at": "2000-01-01T00:00:00", "money": "0.00"},
]


class Run:
    def __init__(self, binary, work):
        self.binary = binary
        self.work = work
        self.problems = []
        self.known = set()
        self.checks = 0

    def convert(self, source, target, *options):
        out = self.work / f"{source.name}.out.{target}"
        run = subprocess.run([self.binary, "convert", str(source), "--to", target, "-o", str(out), "--json", "--overwrite", *options], capture_output=True, text=True, stdin=subprocess.DEVNULL, timeout=120)
        if run.returncode != 0:
            raise SystemExit(f"{source.name} to {target}: {run.stdout}{run.stderr}")
        return out

    def compare(self, label, target, got, want, same):
        self.checks += 1
        before = len(self.problems)
        if len(got) != len(next(iter(want.values()))):
            self.problems.append(f"{label}: {len(got)} rows")
        for index, row in enumerate(got):
            if list(row) != list(want):
                self.problems.append(f"{label}: row {index} has columns {list(row)}")
                break
        for name, values in want.items():
            bad = [(i, value, row.get(name)) for i, (value, row) in enumerate(zip(values, got)) if not same(name, value, row.get(name))]
            if not bad:
                continue
            if (target, name) in KNOWN:
                explains = KNOWN[target, name][1]
                if all(explains(value, moment(actual)) for _, value, actual in bad):
                    self.known.add((target, name))
                    continue
            index, value, actual = bad[0]
            self.problems.append(f"{label}: {name} differs in {len(bad)} rows; row {index} want {value!r:.60} got {actual!r:.60}")
        state = "DIFF" if len(self.problems) > before else "known" if any(key[0] == target for key in self.known) else "PASS"
        print(f"{state:5} {label}")


def kind(value):
    return int if isinstance(value, bson.int64.Int64) else type(value)


def exact(_, a, b):
    if kind(a) is not kind(b):
        return False
    if isinstance(a, float):
        return a == b and math.copysign(1, a) == math.copysign(1, b)
    return a == b


def moment(value):
    if isinstance(value, str):
        value = dt.datetime.fromisoformat(value)
    if not isinstance(value, dt.datetime):
        return value
    if value.utcoffset():
        return value
    return value.replace(tzinfo=None)


def columns():
    return {name: array.to_pylist() for name, array in SOURCE.items()}


def textual():
    want = columns()
    for name in ("day", "moment"):
        want[name] = [None if value is None else value.isoformat() for value in want[name]]
    want["money"] = [None if value is None else str(value) for value in want["money"]]
    return want


def delimited_same(name, want, got):
    if want is None:
        return got == ""
    if name == "real":
        return exact(name, want, float(got))
    if name == "moment":
        return moment(got) == moment(want)
    if name == "flag":
        return got == str(want).lower()
    return got == str(want)


def decoded(value):
    return re.sub(r"_x([0-9A-Fa-f]{4})_", lambda found: chr(int(found[1], 16)), value)


def xlsx_same(name, want, got):
    if want is None or want == "":
        return got is None
    if name == "text":
        return decoded(got) == want
    if name == "long":
        return str(got) == str(want)
    if name == "money":
        return isinstance(got, (int, float)) and float(got) == float(want)
    if name == "real":
        return isinstance(got, (int, float)) and float(got) == want
    if name == "day":
        return got == dt.datetime.combine(want, dt.time())
    if name == "moment":
        return abs(got - want) <= dt.timedelta(milliseconds=1)
    return got == want


def newlines(value):
    return value.replace("\r\n", "\n").replace("\r", "\n")


def office_same(name, want, got):
    if want is None:
        return got == ""
    if name == "text":
        return newlines(got) == newlines(want)
    if name == "long":
        return got == str(want)
    if name == "flag":
        return got == str(want).upper()
    if name == "day":
        return got == want.isoformat()
    if name == "moment":
        return abs(moment(got) - want) < dt.timedelta(seconds=1)
    return math.isclose(float(got), float(want), rel_tol=1e-14, abs_tol=1e-300)


def ods_same(name, want, got):
    if want is None or want == "":
        return got == ""
    if name == "text":
        return got == want.replace("\t", "")
    if name == "long":
        return str(got) == str(want)
    if name == "money":
        return got == str(want)
    if name == "day":
        return got == dt.datetime.combine(want, dt.time())
    return got == want


def ods_rows(out):
    frame = pd.read_excel(out, engine="odf", dtype=object, keep_default_na=False)
    return frame.to_dict("records")


def office_rows(work, out):
    folder = pathlib.Path(tempfile.mkdtemp(prefix="office-", dir=work))
    subprocess.run(["soffice", f"-env:UserInstallation=file://{work}/profile", "--headless", "--convert-to", "csv:Text - txt - csv (StarCalc):44,34,76,1,,1033,false,true,false,false,false", "--outdir", str(folder), str(out)], check=True, stdin=subprocess.DEVNULL, capture_output=True, timeout=180)
    text = next(folder.glob("*.csv")).read_bytes().decode("utf-8")
    return list(csv.DictReader(io.StringIO(text, newline="")))


def cbor_rows(data):
    stream = io.BytesIO(data)
    rows = []
    while stream.tell() < len(data):
        rows.append(cbor2.load(stream))
    return rows[0] if len(rows) == 1 and isinstance(rows[0], list) else rows


def msgpack_rows(data):
    rows = list(msgpack.Unpacker(io.BytesIO(data), raw=False, timestamp=3))
    return rows[0] if len(rows) == 1 and isinstance(rows[0], list) else rows


def outputs(run):
    source = run.work / "tricky.parquet"
    pq.write_table(pa.table(SOURCE), source)

    want = columns()
    want["money"] = textual()["money"]
    table = pyarrow.ipc.open_file(run.convert(source, "arrow")).read_all()
    run.compare("arrow output, read by pyarrow", "arrow", table.to_pylist(), want, exact)
    table = pq.read_table(run.convert(run.work / "tricky.parquet.out.arrow", "parquet"))
    run.compare("parquet output, read by pyarrow", "parquet", table.to_pylist(), want, exact)

    for target, delimiter, options in [("csv", ",", ()), ("tsv", "\t", ()), ("psv", "|", ()), ("delimited-text", ";", ("--output-delimiter", ";"))]:
        out = run.convert(source, target, *options)
        rows = list(csv.DictReader(io.StringIO(out.read_bytes().decode("utf-8-sig"), newline=""), delimiter=delimiter))
        run.compare(f"{target} output, read by Python csv", target, rows, textual(), delimited_same)
        read = duckdb.sql(f"select * from read_csv('{out}', delim='{delimiter}', header=true, all_varchar=true, quote='\"', escape='\"', strict_mode=false, max_line_size=10000000)").fetchall()
        rows = [{name: "" if value is None else value for name, value in zip(SOURCE, row, strict=True)} for row in read]
        run.compare(f"{target} output, read by DuckDB", target, rows, textual(), delimited_same)

    readers = {
        "json": json.loads,
        "jsonl": lambda data: [json.loads(line) for line in data.decode().split("\n") if line],
        "msgpack": msgpack_rows,
        "bson": bson.decode_all,
        "cbor": cbor_rows,
    }
    for target, read in readers.items():
        rows = read(run.convert(source, target).read_bytes())
        typed = target in ("msgpack", "bson", "cbor")
        want = textual()
        if typed:
            want["moment"] = columns()["moment"]
        def stamp(got):
            return moment(got) if isinstance(got, dt.datetime) else got

        same = lambda name, value, got: exact(name, value, stamp(got) if typed and name == "moment" else got) or (not typed and name == "moment" and value is not None and moment(got) == moment(value))
        run.compare(f"{target} output, read by its Python library", target, rows, want, same)

    out = run.convert(source, "xlsx")
    values = [list(row) for row in openpyxl.load_workbook(out).worksheets[0].iter_rows(values_only=True)]
    run.compare("xlsx output, read by openpyxl", "xlsx", [dict(zip(values[0], row, strict=True)) for row in values[1:]], columns(), xlsx_same)
    run.compare("xlsx output, read by LibreOffice", "xlsx", office_rows(run.work, out), columns(), office_same)
    out = run.convert(source, "ods")
    run.compare("ods output, read by LibreOffice", "ods", office_rows(run.work, out), columns(), office_same)
    run.compare("ods output, read by pandas and odfpy", "ods", ods_rows(out), columns(), ods_same)


def read_jsonl(path):
    return [json.loads(line) for line in path.read_text(encoding="utf-8").split("\n") if line]


def inputs(run):
    work = run.work
    database = duckdb.connect()
    database.execute('create table t(id integer, big bigint, text varchar, real double, flag boolean, day date, "at" timestamp, money decimal(12,2))')
    for row in ROWS:
        database.execute("insert into t values (?,?,?,?,?,?,?,?)", list(row.values()))
    want = {name: [row[name] for row in ROWS] for name in ROWS[0]}

    def read_same(name, value, got):
        if name == "at" and value and got:
            return moment(got) == moment(value)
        if name == "money" and value is not None and isinstance(got, float):
            return got == float(value)
        return exact(name, value, got)

    def text_same(name, value, got):
        if name == "text" and value == "":
            return got in ("", None)
        return read_same(name, value, got)

    for name, options, same in [
        ("duck.parquet", "(format parquet)", exact),
        ("duck-v2.parquet", "(format parquet, compression zstd, parquet_version v2)", exact),
        ("duck.csv", "(format csv, header)", text_same),
        ("duck.tsv", "(format csv, delimiter '\t', header)", text_same),
        ("duck.csv.gz", "(format csv, header)", text_same),
        ("duck.json", "(format json, array true)", read_same),
    ]:
        database.execute(f"copy t to '{work / name}' {options}")
        if same is exact:
            same = lambda column, value, got: moment(got) == moment(value) if column == "at" else exact(column, value, got)
        run.compare(f"{name} written by DuckDB", name, read_jsonl(run.convert(work / name, "jsonl")), want, same)

    frame = pd.DataFrame(
        {
            "count": pd.array([1, None, -3], dtype="Int64"),
            "name": ["a", None, ""],
            "ratio": [0.5, float("nan"), 1.25],
            "when": pd.to_datetime(["2024-02-29 01:02:03", None, "1970-01-01 00:00:00"], format="ISO8601"),
            "kind": pd.Categorical(["x", "y", "x"]),
        }
    )
    want = {
        "count": [1, None, -3],
        "name": ["a", None, ""],
        "ratio": [0.5, None, 1.25],
        "when": ["2024-02-29T01:02:03", None, "1970-01-01T00:00:00"],
        "kind": ["x", "y", "x"],
    }

    def frame_same(name, value, got):
        if name == "when" and value and got:
            return moment(got) == moment(value)
        return exact(name, value, got)

    def empty_is_null(name, value, got):
        return got is None if value == "" else frame_same(name, value, got)

    frame.to_parquet(work / "pandas.parquet")
    frame.to_feather(work / "pandas.feather")
    frame.to_excel(work / "pandas.xlsx", index=False)
    frame.to_excel(work / "pandas.ods", index=False, engine="odf")
    frame.to_json(work / "pandas.json", orient="records", date_format="iso")
    for name, same in [("pandas.parquet", frame_same), ("pandas.feather", frame_same), ("pandas.xlsx", empty_is_null), ("pandas.ods", empty_is_null), ("pandas.json", frame_same)]:
        run.compare(f"{name} written by pandas", name, read_jsonl(run.convert(work / name, "jsonl")), want, same)


def database_inputs(run):
    work = run.work
    records = [
        {"n": 9007199254740993, "s": "00123", "x": 0.1, "b": True, "at": dt.datetime(2024, 2, 29, 23, 59, 59, 999000)},
        {"n": -9223372036854775808, "s": "عربي 🙂\na|b", "x": -0.0, "b": False, "at": dt.datetime(1969, 12, 31, 23, 59, 59, 1000)},
        {"n": None, "s": "", "x": None, "b": None, "at": None},
    ]
    want = {name: [record[name] for record in records] for name in records[0]}
    aware = [{**record, "at": record["at"] and record["at"].replace(tzinfo=dt.timezone.utc)} for record in records]
    text = [{**record, "at": record["at"] and record["at"].isoformat()} for record in records]
    (work / "msgpack.msgpack").write_bytes(msgpack.packb(aware, datetime=True))
    (work / "cbor2.cbor").write_bytes(cbor2.dumps(aware, datetime_as_timestamp=False))
    (work / "pymongo.bson").write_bytes(b"".join(bson.encode(record) for record in records))
    (work / "python.jsonl").write_text("".join(json.dumps(record, ensure_ascii=False) + "\n" for record in text), encoding="utf-8")
    with open(work / "python.psv", "w", encoding="utf-8", newline="") as handle:
        writer_ = csv.DictWriter(handle, list(want), delimiter="|")
        writer_.writeheader()
        writer_.writerows(text)

    def moment_same(name, value, got):
        if name == "at" and value is not None and got is not None:
            return dt.datetime.fromisoformat(got).replace(tzinfo=None) == value
        return exact(name, value, got)

    def delimited_in(name, value, got):
        if value == "" or value is None:
            return got in ("", None)
        return moment_same(name, value, got)

    for name, same in [("msgpack.msgpack", moment_same), ("cbor2.cbor", moment_same), ("pymongo.bson", moment_same), ("python.jsonl", moment_same), ("python.psv", delimited_in)]:
        source = work / name
        rows = json.loads(run.convert(source, "json").read_bytes()) if name.endswith(".jsonl") else read_jsonl(run.convert(source, "jsonl"))
        run.compare(f"{name} written by its Python library", name, rows, want, same)

    want = {"n": [1, -9223372036854775808, None], "s": ["00123", "عربي 🙂\na", ""], "x": [0.1, -0.0, None], "b": [True, False, None]}
    table = pa.table({"n": pa.array(want["n"], pa.int64()), "s": pa.array(want["s"]), "x": pa.array(want["x"], pa.float64()), "b": pa.array(want["b"])})
    pyarrow.orc.write_table(table, work / "pyarrow.orc")
    run.compare("pyarrow.orc written by pyarrow", "orc", read_jsonl(run.convert(work / "pyarrow.orc", "jsonl")), want, exact)
    fields = [("n", "long"), ("s", "string"), ("x", "double"), ("b", "boolean")]
    schema = fastavro.parse_schema({"type": "record", "name": "row", "fields": [{"name": name, "type": ["null", kind_]} for name, kind_ in fields]})
    with open(work / "fastavro.avro", "wb") as handle:
        fastavro.writer(handle, schema, table.to_pylist(), codec="deflate")
    run.compare("fastavro.avro written by fastavro", "avro", read_jsonl(run.convert(work / "fastavro.avro", "jsonl")), want, exact)

    path = work / "python.sqlite"
    path.unlink(missing_ok=True)
    database = sqlite3.connect(path)
    database.execute("create table t(id integer, big integer, name text, ratio real, raw blob, day date, flag boolean)")
    rows = [
        (1, 9007199254740993, "00123", 0.1, b"\x00\xff", "2024-02-29", 1),
        (2, -9223372036854775808, "عربي 🙂\na,b", -0.0, b"", "1899-12-31", 0),
        (3, None, "", 1e300, None, None, None),
    ]
    database.executemany("insert into t values (?,?,?,?,?,?,?)", rows)
    database.commit()
    database.close()
    want = dict(zip(["id", "big", "name", "ratio", "raw", "day", "flag"], map(list, zip(*rows))))
    want["raw"] = ["base64:AP8=", "base64:", None]
    run.compare("python.sqlite written by Python sqlite3", "sqlite", read_jsonl(run.convert(path, "jsonl")), want, exact)

    moments = [dt.datetime(2024, 2, 29, 1, 2, 3), None, dt.datetime(1960, 1, 1)]
    days = [dt.date(2024, 2, 29), None, dt.date(1900, 1, 1)]
    columns_ = {"n": [1, -2, 3], "x": [0.1, None, 1e30], "s": ["a", "عربي", ""], "d": days, "at": moments}
    frame = pd.DataFrame(columns_)
    want = dict(columns_)
    want["d"] = [None if value is None else value.isoformat() for value in days]
    want["at"] = [None if value is None else value.isoformat() for value in moments]

    def same(name, value, got):
        if name == "n":
            return got == value
        if name == "at" and value and got:
            return moment(got) == moment(value)
        return exact(name, value, got)

    pyreadstat.write_dta(frame, str(work / "readstat.dta"))
    run.compare("readstat.dta written by pyreadstat", "dta", read_jsonl(run.convert(work / "readstat.dta", "jsonl")), want, same)
    pyreadstat.write_xport(frame.rename(columns=str.upper), str(work / "readstat.xpt"), file_format_version=5)
    upper = {name.upper(): values for name, values in want.items()}
    run.compare("readstat.xpt written by pyreadstat", "xpt", read_jsonl(run.convert(work / "readstat.xpt", "jsonl", "--input-encoding", "utf-8")), upper, lambda name, value, got: same(name.lower(), value, got))

    stata = pd.DataFrame({"n": [1, -2, 3], "s": ["a", "عربي 🙂", ""], "at": pd.to_datetime(["2024-02-29 01:02:03.456", None, "1960-01-01 00:00:00"], format="ISO8601")})
    stata.to_stata(work / "pandas.dta", write_index=False, version=118, convert_dates={"at": "tc"})
    want = {"n": [1, -2, 3], "s": ["a", "عربي 🙂", ""], "at": ["2024-02-29T01:02:03.456", None, "1960-01-01T00:00:00"]}
    run.compare("pandas.dta written by pandas", "dta", read_jsonl(run.convert(work / "pandas.dta", "jsonl")), want, same)

    writer = shapefile.Writer(dbf=str(work / "pyshp.dbf"), encoding="utf-8")
    for name, field, size, decimals in [("name", "C", 40, 0), ("n", "N", 12, 0), ("x", "N", 20, 6), ("d", "D", 8, 0), ("b", "L", 1, 0)]:
        writer.field(name, field, size, decimals)
    writer.record("00123", 5, 0.125, dt.date(2024, 2, 29), True)
    writer.record("عربي", -7, None, None, None)
    writer.close()
    want = {"name": ["00123", "عربي"], "n": [5, -7], "x": ["0.125000", None], "d": ["2024-02-29", None], "b": [True, None]}
    run.compare("pyshp.dbf written by pyshp", "dbf", read_jsonl(run.convert(work / "pyshp.dbf", "jsonl", "--input-encoding", "utf-8")), want, exact)

    root = ET.Element("rows")
    values = [("00123", "1.50"), ('a<b & "c"\nline', "-0"), ("عربي 🙂", "9007199254740993"), ("  pad  ", "")]
    for index, (name, value) in enumerate(values):
        row = ET.SubElement(root, "row", id=str(index))
        ET.SubElement(row, "name").text = name
        ET.SubElement(row, "v").text = value
    ET.ElementTree(root).write(work / "elementtree.xml", encoding="utf-8", xml_declaration=True)
    want = {"@id": ["0", "1", "2", "3"], "name": [name.strip() for name, _ in values], "v": [value or None for _, value in values]}
    run.compare("elementtree.xml written by ElementTree", "xml", read_jsonl(run.convert(work / "elementtree.xml", "jsonl")), want, exact)


def main():
    parser = argparse.ArgumentParser(description="Check table conversions against programs that share no code with Iqleb.")
    parser.add_argument("binary")
    parser.add_argument("--keep")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as temporary:
        work = pathlib.Path(args.keep or temporary).resolve()
        work.mkdir(parents=True, exist_ok=True)
        run = Run(str(pathlib.Path(args.binary).resolve()), work)
        print(f"pyarrow {pa.__version__}, duckdb {duckdb.__version__}, pandas {pd.__version__}, openpyxl {openpyxl.__version__}, pyreadstat {pyreadstat.__version__}, pyshp {shapefile.__version__}, fastavro {fastavro.__version__}")
        outputs(run)
        inputs(run)
        database_inputs(run)
    for key in KNOWN.keys() - run.known:
        run.problems.append(f"{key[0]} {key[1]} no longer differs; remove it from KNOWN (#{KNOWN[key][0]})")
    for target, name in sorted(run.known):
        print(f"known: {target} {name} (#{KNOWN[target, name][0]})")
    print(f"{run.checks} checks, {len(run.problems)} problems")
    for problem in run.problems:
        print(problem, file=sys.stderr)
    return 1 if run.problems else 0


if __name__ == "__main__":
    sys.exit(main())
