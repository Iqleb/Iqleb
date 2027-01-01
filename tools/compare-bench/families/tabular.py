import csv
import datetime
import json
import random

from harness import Case

from .common import (
    DUCKDB,
    call,
    command,
    common_versions,
    filee,
    generate,
    iqleb,
    libreoffice,
    python,
    rustyfiles,
)

ROWS = 200_000
CITIES = ["Vienna", "Graz", "Linz", "Amman", "Riyadh", "Cairo", "Berlin", "Oslo"]
HEADER = ["id", "account", "amount", "quantity", "active", "created", "city", "category", "status", "note"]


def rows():
    chooser = random.Random(1337)
    start = datetime.date(2020, 1, 1)
    for index in range(1, ROWS + 1):
        yield [
            index,
            chooser.randrange(10_000, 99_999),
            round(chooser.uniform(-500, 5000), 2),
            chooser.randrange(1, 100),
            chooser.random() < 0.5,
            (start + datetime.timedelta(days=chooser.randrange(2000))).isoformat(),
            chooser.choice(CITIES),
            f"cat-{chooser.randrange(40)}",
            chooser.choice(["open", "closed", "pending"]),
            f"order {index} from customer {chooser.randrange(1_000_000)}",
        ]


def write_csv(path, delimiter=","):
    with open(path, "w", newline="") as handle:
        writer = csv.writer(handle, delimiter=delimiter)
        writer.writerow(HEADER)
        writer.writerows(rows())


ID_SUM = ROWS * (ROWS + 1) // 2


def expect(count, total, got_count, got_total):
    if (got_count, got_total) != (count, total):
        raise ValueError(f"{got_count} rows with id sum {got_total}, expected {count} and {total}")
    return f"{got_count} rows, id sum matches"


def keyed(records):
    found, total = 0, 0
    for record in records:
        lowered = {str(key).lower(): value for key, value in record.items()}
        found += 1
        total += int(float(lowered["id"]))
    return expect(ROWS, ID_SUM, found, total)


def check_csv(path):
    with open(path, newline="", encoding="utf-8-sig") as handle:
        return keyed(csv.DictReader(handle))


def check_parquet(path):
    import pyarrow.parquet

    table = pyarrow.parquet.read_table(path)
    names = {name.lower(): name for name in table.column_names}
    ids = table.column(names["id"]).to_pylist()
    return expect(ROWS, ID_SUM, len(ids), sum(int(value) for value in ids))


def check_sheet(path):
    import python_calamine

    values = python_calamine.CalamineWorkbook.from_path(str(path)).get_sheet_by_index(0).to_python()
    header = [str(name).lower() for name in values[0]]
    column = header.index("id")
    body = values[1:]
    return expect(ROWS, ID_SUM, len(body), sum(int(float(row[column])) for row in body))


def check_json(path):
    with open(path, encoding="utf-8-sig") as handle:
        text = handle.read()
    try:
        document = json.loads(text)
    except json.JSONDecodeError:
        document = [json.loads(line) for line in text.splitlines() if line.strip()]
    return keyed(document)


def one_liner(paths, code, suffix):
    return python(paths, "import sys\n" + code, suffix)


def duckdb(suffix, statement, setup=""):
    def builder(source, output):
        sql = f"SET autoinstall_known_extensions=false; {setup}" + statement.format(source=source, output=output)
        return [DUCKDB, "-no-agent", "-c", sql]

    return command(suffix, builder)


def workbook_tools(paths, source_kind):
    reader = "read_csv" if source_kind == "csv" else "read_parquet"
    polars = f"import polars; polars.{reader}(sys.argv[1]).write_excel(sys.argv[2])"
    pandas = f"import pandas; pandas.{reader}(sys.argv[1]).to_excel(sys.argv[2], index=False, engine='xlsxwriter')"
    tools = {
        "iqleb": iqleb(paths, "xlsx"),
        "duckdb": duckdb(
            "xlsx",
            "COPY (FROM " + reader + "('{source}')) TO '{output}' (FORMAT xlsx, HEADER true);",
            "LOAD excel; ",
        ),
        "polars": one_liner(paths, polars, "xlsx"),
        "pandas": one_liner(paths, pandas, "xlsx"),
    }
    if source_kind == "csv":
        tools["gnumeric"] = command("xlsx", lambda source, output: ["/usr/bin/ssconvert", source, output])
        tools["libreoffice"] = libreoffice("xlsx", "xlsx")
        tools["filee"] = filee(paths, "xlsx")
        tools["rustyfiles"] = rustyfiles(paths, "xlsx")
    return tools


def make_parquet(source):
    def build(target):
        import pyarrow.csv
        import pyarrow.parquet

        pyarrow.parquet.write_table(pyarrow.csv.read_csv(source), target, compression="snappy")

    return build


def make_converted(source, argv):
    def build(target):
        call(*argv(source, target))

    return build


def make_orc(source):
    def build(target):
        import pyarrow.csv
        import pyarrow.orc

        pyarrow.orc.write_table(pyarrow.csv.read_csv(source), target)

    return build


def make_avro(target):
    import fastavro

    kinds = ["long", "long", "double", "long", "boolean", "string", "string", "string", "string", "string"]
    schema = {
        "type": "record",
        "name": "order",
        "fields": [{"name": name, "type": kind} for name, kind in zip(HEADER, kinds)],
    }
    with open(target, "wb") as handle:
        fastavro.writer(handle, schema, (dict(zip(HEADER, row)) for row in rows()), codec="deflate")


def make_msgpack(target):
    import msgpack

    target.write_bytes(msgpack.packb([dict(zip(HEADER, row)) for row in rows()]))


def make_geojson(target):
    features = [
        {
            "type": "Feature",
            "geometry": {"type": "Point", "coordinates": [(row[0] % 360) - 180, (row[0] % 170) - 85]},
            "properties": dict(zip(HEADER, row)),
        }
        for row in rows()
    ]
    target.write_text(json.dumps({"type": "FeatureCollection", "features": features}))


def make_xml(target):
    with open(target, "w") as handle:
        handle.write('<?xml version="1.0" encoding="UTF-8"?>\n<orders>\n')
        for row in rows():
            body = "".join(f"<{name}>{value}</{name}>" for name, value in zip(HEADER, row))
            handle.write(f"<order>{body}</order>\n")
        handle.write("</orders>\n")


def make_dbf(source):
    def build(target):
        work = target.with_suffix("")
        work.mkdir(exist_ok=True)
        types = ["-oo", "AUTODETECT_TYPE=YES", "-oo", "AUTODETECT_WIDTH=YES", "-oo", "AUTODETECT_SIZE_LIMIT=0"]
        call("/usr/bin/ogr2ogr", "-f", "ESRI Shapefile", *types, work / "table", source)
        produced = next(work.rglob("*.dbf"))
        produced.replace(target)

    return build


def make_stata(source):
    def build(target):
        import pandas

        pandas.read_csv(source).to_stata(target, write_index=False, version=118)

    return build


def cases(corpus, paths):
    table_csv = generate(corpus / "orders.csv", write_csv)
    parquet = generate(corpus / "orders.parquet", make_parquet(table_csv))
    workbook = generate(
        corpus / "orders.xlsx",
        make_converted(table_csv, lambda a, b: [paths["bench_python"], "-c",
            "import sys,pandas; pandas.read_csv(sys.argv[1]).to_excel(sys.argv[2],index=False,engine='xlsxwriter')", a, b]),
    )
    sheet = generate(
        corpus / "orders.ods",
        make_converted(table_csv, lambda a, b: ["/usr/bin/ssconvert", a, b]),
    )
    avro = generate(corpus / "orders.avro", make_avro)
    orc = generate(corpus / "orders.orc", make_orc(table_csv))
    packed = generate(corpus / "orders.msgpack", make_msgpack)
    geo = generate(corpus / "orders.geojson", make_geojson)
    xml = generate(corpus / "orders.xml", make_xml)
    dbf = generate(corpus / "orders.dbf", make_dbf(table_csv))
    stata = generate(corpus / "orders.dta", make_stata(table_csv))
    size = f"{ROWS:,} rows x {len(HEADER)} columns"
    frames = lambda reader, writer: f"import pandas; pandas.{reader}(sys.argv[1]).{writer}"

    return [
        Case("csv_to_xlsx", "tabular", f"CSV to Excel ({size})", [table_csv], workbook_tools(paths, "csv"), check_sheet),
        Case("parquet_to_xlsx", "tabular", f"Parquet to Excel ({size})", [parquet], workbook_tools(paths, "parquet"), check_sheet),
        Case("xlsx_to_csv_apps", "tabular", f"Excel to CSV ({size})", [workbook], {
            "iqleb": iqleb(paths, "csv"),
            "duckdb": duckdb("csv", "COPY (FROM read_xlsx('{source}')) TO '{output}' (FORMAT csv, HEADER);", "LOAD excel; "),
            "xlsx2csv": command("csv", lambda s, o: ["/opt/bench-venv/bin/xlsx2csv", s, o]),
            "gnumeric": command("csv", lambda s, o: ["/usr/bin/ssconvert", s, o]),
            "libreoffice": libreoffice("csv", "csv"),
            "filee": filee(paths, "csv"),
            "rustyfiles": rustyfiles(paths, "csv"),
        }, check_csv),
        Case("csv_to_json_apps", "tabular", f"CSV to JSON ({size})", [table_csv], {
            "iqleb": iqleb(paths, "json"),
            "duckdb": duckdb("json", "COPY (FROM read_csv('{source}')) TO '{output}' (FORMAT json, ARRAY true);"),
            "polars": one_liner(paths, "import polars; polars.read_csv(sys.argv[1]).write_json(sys.argv[2])", "json"),
            "pandas": one_liner(paths, frames("read_csv", "to_json(sys.argv[2], orient='records')"), "json"),
            "miller": command("json", lambda s, o: ["/usr/local/bin/mlr", "--icsv", "--ojson", "cat", s], stdout=True),
            "filee": filee(paths, "json"),
            "rustyfiles": rustyfiles(paths, "json"),
        }, check_json),
        Case("ods_to_csv", "tabular", f"OpenDocument sheet to CSV ({size})", [sheet], {
            "iqleb": iqleb(paths, "csv"),
            "pandas": one_liner(paths, frames("read_excel", "to_csv(sys.argv[2], index=False)").replace("(sys.argv[1])", "(sys.argv[1], engine='calamine')"), "csv"),
            "gnumeric": command("csv", lambda s, o: ["/usr/bin/ssconvert", s, o]),
            "libreoffice": libreoffice("csv", "csv"),
            "filee": filee(paths, "csv"),
            "rustyfiles": rustyfiles(paths, "csv"),
        }, check_csv),
        Case("avro_to_parquet", "tabular", f"Avro to Parquet ({size})", [avro], {
            "iqleb": iqleb(paths, "parquet"),
            "duckdb": duckdb("parquet", "COPY (FROM read_avro('{source}')) TO '{output}' (FORMAT parquet, COMPRESSION snappy);", "LOAD avro; "),
            "polars": one_liner(paths, "import polars; polars.read_avro(sys.argv[1]).write_parquet(sys.argv[2], compression='snappy')", "parquet"),
        }, check_parquet),
        Case("orc_to_parquet", "tabular", f"ORC to Parquet ({size})", [orc], {
            "iqleb": iqleb(paths, "parquet"),
            "pyarrow": one_liner(paths, "import pyarrow.orc, pyarrow.parquet; pyarrow.parquet.write_table(pyarrow.orc.read_table(sys.argv[1]), sys.argv[2], compression='snappy')", "parquet"),
        }, check_parquet),
        Case("msgpack_to_json", "tabular", f"MessagePack to JSON ({size})", [packed], {
            "iqleb": iqleb(paths, "json"),
            "msgpack": one_liner(paths, "import json, msgpack; open(sys.argv[2],'w').write(json.dumps(msgpack.unpackb(open(sys.argv[1],'rb').read())))", "json"),
        }, check_json),
        Case("geojson_to_csv", "tabular", f"GeoJSON points to CSV ({ROWS:,} features)", [geo], {
            "iqleb": iqleb(paths, "csv"),
            "ogr2ogr": command("csv", lambda s, o: ["/usr/bin/ogr2ogr", "-f", "CSV", o, s, "-lco", "GEOMETRY=AS_WKT"]),
            "duckdb": duckdb("csv", "COPY (SELECT * REPLACE (ST_AsText(geom) AS geom) FROM st_read('{source}')) TO '{output}' (FORMAT csv, HEADER);", "LOAD spatial; "),
            "filee": filee(paths, "csv"),
        }, check_csv),
        Case("xml_to_csv", "tabular", f"XML records to CSV ({size})", [xml], {
            "iqleb": iqleb(paths, "csv"),
            "pandas": one_liner(paths, frames("read_xml", "to_csv(sys.argv[2], index=False)"), "csv"),
            "filee": filee(paths, "csv"),
        }, check_csv),
        Case("dbf_to_csv", "tabular", f"dBase (DBF) to CSV ({size})", [dbf], {
            "iqleb": iqleb(paths, "csv"),
            "ogr2ogr": command("csv", lambda s, o: ["/usr/bin/ogr2ogr", "-f", "CSV", o, s]),
            "csvkit": command("csv", lambda s, o: ["/opt/bench-venv/bin/in2csv", s], stdout=True),
        }, check_csv),
        Case("stata_to_csv", "tabular", f"Stata to CSV ({size})", [stata], {
            "iqleb": iqleb(paths, "csv"),
            "pandas": one_liner(paths, frames("read_stata", "to_csv(sys.argv[2], index=False)"), "csv"),
            "pyreadstat": one_liner(paths, "import pyreadstat; pyreadstat.read_dta(sys.argv[1])[0].to_csv(sys.argv[2], index=False)", "csv"),
        }, check_csv),
    ]


def versions(paths):
    names = ["iqleb", "duckdb", "polars", "pandas", "pyarrow", "calamine", "libreoffice", "ssconvert",
             "ogr2ogr", "miller", "msgpack", "pyreadstat", "filee", "rustyfiles"]
    return common_versions(paths, names)
