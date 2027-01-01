import argparse
import json
import pathlib
import subprocess
import sys
import tempfile
import zipfile
from xml.etree import ElementTree

from osgeo import gdal, ogr, osr

gdal.UseExceptions()

ARABIC = "قرية 7"
SPECIAL = 'Well <A> & "B"'
EXTENSION = "{https://github.com/Iqleb/Iqleb}"
POINTS = ("POINT (31.235711600000003 30.0444196)", "POINT (-179.9999999 -89.5)")
MULTIPOINT = ("MULTIPOINT ((1 2),(3 4))",)
LINES = ("LINESTRING (1 2,3 4,5 6)", "MULTILINESTRING ((1 2,3 4),(5 6,7 8))")
POLYGONS = (
    "POLYGON ((10 10,10 20,20 20,20 10,10 10),(12 12,14 12,14 14,12 14,12 12))",
    "MULTIPOLYGON (((0 0,0 1,1 1,0 0)),((5 5,5 6,6 6,5 5),(5.2 5.4,5.4 5.6,5.2 5.6,5.2 5.4)))",
)
HEIGHTS = ("POINT Z (1 2 -3.5)", "POINT Z (4 5 0)")
EVERYTHING = POINTS + MULTIPOINT + LINES + POLYGONS + HEIGHTS + (
    None,
    "GEOMETRYCOLLECTION (POINT (1 1),LINESTRING (1 1,2 2))",
)
LAYERS = (
    ("point", POINTS, ogr.wkbPoint),
    ("multipoint", MULTIPOINT, ogr.wkbMultiPoint),
    ("line", LINES, ogr.wkbUnknown),
    ("polygon", POLYGONS, ogr.wkbUnknown),
    ("height", HEIGHTS, ogr.wkbPoint25D),
    ("height-measure", ("LINESTRING ZM (1 2 3 4,5 6 7 8)",), ogr.wkbLineStringZM),
    ("measure", ("POINT M (1 2 9)",), ogr.wkbPointM),
)
RESULTS = []


def check(name, got, want):
    ok = got == want
    label = "ok" if ok else "DIFFERENT"
    RESULTS.append(label)
    print(f"{label}: {name}" + ("" if ok else f": got {got!r}, want {want!r}"))


def call(*command):
    return subprocess.run(
        [str(part) for part in command],
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=300,
    )


def run(*command):
    done = call(*command)
    if done.returncode:
        raise RuntimeError(f"{command}: exit {done.returncode}: {done.stderr}")
    return done.stdout + done.stderr


def make(driver, path, shapes, kind, options=(), dataset_options=()):
    reference = osr.SpatialReference()
    reference.ImportFromEPSG(4326)
    reference.SetAxisMappingStrategy(osr.OAMS_TRADITIONAL_GIS_ORDER)
    data = ogr.GetDriverByName(driver).CreateDataSource(str(path), list(dataset_options))
    layer = data.CreateLayer("sites", reference, kind, list(options))
    for name, field_type in (
        ("label", ogr.OFTString),
        ("small", ogr.OFTInteger),
        ("big", ogr.OFTInteger64),
        ("ratio", ogr.OFTReal),
        ("day", ogr.OFTDate),
    ):
        layer.CreateField(ogr.FieldDefn(name, field_type))
    for index, text in enumerate(shapes):
        feature = ogr.Feature(layer.GetLayerDefn())
        feature["label"] = ARABIC if index == 0 else f"row {index}"
        if index == 0:
            feature["small"] = -42
            feature["big"] = 9007199254740993
            feature["ratio"] = 0.1
            feature["day"] = "2026/04/09"
        if text:
            feature.SetGeometry(ogr.CreateGeometryFromWkt(text))
        layer.CreateFeature(feature)
    data = None


def shape(geometry, loose):
    if geometry is None:
        return None
    kind = ogr.GT_Flatten(geometry.GetGeometryType())
    if loose and kind in (ogr.wkbMultiPoint, ogr.wkbMultiLineString, ogr.wkbMultiPolygon):
        kind = ogr.wkbGeometryCollection
    dimensions = (bool(geometry.Is3D()), bool(geometry.IsMeasured()))
    if geometry.GetGeometryCount():
        parts = [geometry.GetGeometryRef(n) for n in range(geometry.GetGeometryCount())]
        return (kind, [shape(part, loose) for part in parts])
    points = [geometry.GetPointZM(n) for n in range(geometry.GetPointCount())]
    return (
        kind,
        dimensions,
        [(x, y, z if dimensions[0] else None, m if dimensions[1] else None) for x, y, z, m in points],
    )


def read(path, layer=None):
    data = gdal.OpenEx(str(path), gdal.OF_VECTOR)
    layers = [data.GetLayerByName(layer)] if layer else [data.GetLayer(n) for n in range(data.GetLayerCount())]
    rows = []
    for one in layers:
        for feature in one:
            rows.append((feature.GetGeometryRef() and feature.GetGeometryRef().Clone(), feature.items()))
    return rows


def opens(path):
    try:
        gdal.OpenEx(str(path), gdal.OF_VECTOR)
    except RuntimeError:
        return False
    return True


def rows_of(path):
    return [json.loads(line) for line in path.read_text().splitlines()]


def normal(row):
    out = {}
    for key, value in row.items():
        if value is None or key not in ("label", "small", "big", "ratio", "day"):
            continue
        if key == "ratio":
            value = float(value)
        elif key == "day":
            value = str(value).replace("/", "-")
        out[key] = str(value)
    return out


def expected(count):
    first = {"label": ARABIC, "small": "-42", "big": "9007199254740993", "ratio": "0.1", "day": "2026-04-09"}
    return [first] + [{"label": f"row {n}"} for n in range(1, count)]


def read_checks(folder, iqleb, name, source, count, loose=False):
    output = folder / f"{name}.jsonl"
    run(iqleb, "convert", source, "--to", "jsonl", "-o", output)
    got = rows_of(output)
    truth = read(source)
    check(f"read {name}: rows", (len(got), len(truth)), (count, count))
    check(
        f"read {name}: geometry",
        [shape(ogr.CreateGeometryFromWkt(r["geometry"]) if r["geometry"] else None, loose) for r in got],
        [shape(geometry, loose) for geometry, _ in truth],
    )
    check(f"read {name}: values", [normal(r) for r in got], expected(count))


def inputs(folder, iqleb):
    for name, shapes, kind in LAYERS:
        for driver, suffix, options in (("ESRI Shapefile", "shp", ["ENCODING=UTF-8"]), ("GPKG", "gpkg", [])):
            source = folder / f"{name}.{suffix}"
            make(driver, source, shapes, kind, options)
            read_checks(folder, iqleb, f"{name}-{suffix}", source, len(shapes))
    for name, driver, file, loose in (
        ("geojson", "GeoJSON", "all.geojson", False),
        ("kml", "KML", "plain.kml", True),
        ("libkml", "LIBKML", "library.kml", True),
        ("kmz", "LIBKML", "library.kmz", True),
    ):
        make(driver, folder / file, EVERYTHING, ogr.wkbUnknown)
        read_checks(folder, iqleb, name, folder / file, len(EVERYTHING), loose)
    for name, text, kind, layer in (
        ("waypoints", "POINT Z (1.25 2.5 3)", ogr.wkbPoint25D, "waypoints"),
        ("routes", "LINESTRING (1 2,3 4)", ogr.wkbLineString, "routes"),
        ("tracks", "MULTILINESTRING Z ((1 2 3,3 4 5),(5 6 7,7 8 9))", ogr.wkbMultiLineString25D, "tracks"),
    ):
        source = folder / f"{name}.gpx"
        make("GPX", source, (text,), kind, dataset_options=["GPX_USE_EXTENSIONS=YES"])
        output = folder / f"{name}-gpx.jsonl"
        run(iqleb, "convert", source, "--to", "jsonl", "-o", output)
        got = rows_of(output)
        truth = ogr.CreateGeometryFromWkt(text) if name == "tracks" else read(source, layer)[0][0]
        check(
            f"read {name}-gpx: geometry",
            [shape(ogr.CreateGeometryFromWkt(r["geometry"]), False) for r in got],
            [shape(truth, False)],
        )
        check(f"read {name}-gpx: values", [normal(r) for r in got], expected(1))


def outputs(folder, iqleb):
    source = folder / "all.geojson"
    truth = read(source)
    for suffix, loose in (("geojson", False), ("kml", True), ("kmz", True)):
        for origin in (source, folder / "polygon.gpkg", folder / "line.shp"):
            output = folder / f"from-{origin.stem}-{origin.suffix[1:]}.{suffix}"
            run(iqleb, "convert", origin, "--to", suffix, "-o", output)
            if suffix == "kmz":
                check(f"GDAL opens {output.name}", opens(output), True)
                with zipfile.ZipFile(output) as package:
                    output = output.with_suffix(".unzipped.kml")
                    output.write_bytes(package.read("doc.kml"))
            got = read(output)
            want = read(origin)
            name = f"write {suffix} from {origin.name}"
            check(
                f"{name}: geometry",
                [shape(geometry, loose) for geometry, _ in got],
                [shape(geometry, loose) for geometry, _ in want],
            )
            check(
                f"{name}: values",
                [normal(row) for _, row in got],
                expected(len(truth) if origin == source else len(want)),
            )
    for name, shapes, layer in (
        ("waypoints", ("POINT Z (31.235711600000003 30.0444196 23.5)",), "waypoints"),
        ("routes", ("LINESTRING Z (1 2 3,3 4 5)",), "routes"),
        ("tracks", ("MULTILINESTRING Z ((1 2 3,3 4 5),(5 6 7,7 8 9))",), "tracks"),
    ):
        source = folder / f"gpx-{name}.geojson"
        make("GeoJSON", source, shapes, ogr.wkbUnknown)
        output = folder / f"written-{name}.gpx"
        run(iqleb, "convert", source, "--to", "gpx", "-o", output)
        got = read(output, layer)
        truth = [geometry for geometry, _ in read(source)]
        if name == "waypoints":
            check("write gpx waypoints: elevation", got[0][1].get("ele"), 23.5)
        else:
            points = read(output, f"{name[:-1]}_points")
            heights = [3.0, 5.0] if name == "routes" else [3.0, 5.0, 7.0, 9.0]
            check(f"write gpx {name}: elevations", [row.get("ele") for _, row in points], heights)
        truth[0].FlattenTo2D()
        for geometry, _ in got:
            geometry.FlattenTo2D()
        check(
            f"write gpx {name}: geometry",
            [shape(geometry, False) for geometry, _ in got],
            [shape(geometry, False) for geometry in truth],
        )
        values = [{k: v for k, v in normal(row).items() if k != "big"} for _, row in got]
        check(f"write gpx {name}: values", values, [{k: v for k, v in expected(1)[0].items() if k != "big"}])
        big = ElementTree.parse(output).findtext(f".//{EXTENSION}big")
        check(f"write gpx {name}: large integer text", big, "9007199254740993")


def point(properties):
    return {"type": "Feature", "properties": properties, "geometry": {"type": "Point", "coordinates": [1, 2]}}


def converted(folder, iqleb, name, text, source_suffix, target, *options):
    source = folder / f"{name}.{source_suffix}"
    source.write_text(text)
    output = folder / f"{name}-out.{target}"
    done = call(iqleb, "convert", source, "--to", target, "-o", output, *options)
    return done, output


def former_defects(folder, iqleb, schema):
    text = json.dumps(point({"name": SPECIAL, "desc": ARABIC, "pop": 5}))
    _, output = converted(folder, iqleb, "schema", text, "geojson", "gpx")
    check("write gpx: GDAL reads an extension value", read(output, "waypoints")[0][1].get("pop"), 5)
    if schema:
        done = call("xmllint", "--noout", "--schema", schema, output)
        check("write gpx: validates against GPX 1.1", done.returncode, 0)

    values = {"name": " N ", "code": "  007  ", "empty": ""}
    for target in ("kml", "gpx"):
        _, output = converted(folder, iqleb, f"space-{target}", json.dumps(point(values)), "geojson", target)
        back = folder / f"space-{target}.jsonl"
        run(iqleb, "convert", output, "--to", "jsonl", "-o", back)
        row = rows_of(back)[0]
        check(f"round trip {target}: spaces and empty string", {k: row.get(k) for k in values}, values)

    done, output = converted(
        folder, iqleb, "names", json.dumps(point({"a b": "space", "a_b": "under"})), "geojson", "gpx"
    )
    got = {child.tag: child.text for child in ElementTree.parse(output).find(".//{*}extensions")}
    check("write gpx: two names stay two elements", got, {f"{EXTENSION}a_b": "under", f"{EXTENSION}a_b_2": "space"})
    check("write gpx: the renamed column is noted", "exact names of 1 columns" in done.stderr, True)

    track = (
        '<gpx version="1.1" creator="check" xmlns="http://www.topografix.com/GPX/1/1"><trk><name>T</name>'
        '<trkseg><trkpt lat="1" lon="2"><time>2026-04-09T10:00:00Z</time></trkpt>'
        '<trkpt lat="3" lon="4"/></trkseg>{}</trk></gpx>'
    )
    done, _ = converted(folder, iqleb, "empty-segment", track.format("<trkseg/>"), "gpx", "geojson")
    check("empty track segment", done.returncode, 0)
    done, _ = converted(folder, iqleb, "timed-track", track.format(""), "gpx", "geojson", "--fail-on-loss")
    check("default track table: dropped time is a loss", (done.returncode, "geodataDropped" in done.stderr), (3, True))

    text = json.dumps(
        {"type": "FeatureCollection", "features": [point({"v": 9007199254740993}), point({"v": 0.5})]}
    )
    _, output = converted(folder, iqleb, "large", text, "geojson", "jsonl")
    check("large integer beside a fraction", str(rows_of(output)[0]["v"]), "9007199254740993")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("iqleb", type=pathlib.Path)
    parser.add_argument("--gpx-schema", type=pathlib.Path)
    arguments = parser.parse_args()
    iqleb = arguments.iqleb.resolve()
    with tempfile.TemporaryDirectory() as temporary:
        folder = pathlib.Path(temporary)
        inputs(folder, iqleb)
        outputs(folder, iqleb)
        former_defects(folder, iqleb, arguments.gpx_schema)

    bad = RESULTS.count("DIFFERENT")
    print(f"{len(RESULTS)} checks, {bad} differences")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
