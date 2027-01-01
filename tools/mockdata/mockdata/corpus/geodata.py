from __future__ import annotations

import json
from typing import Iterator
from xml.sax.saxutils import escape, quoteattr

from . import FAMILIES, Member, derive

FORMATS = ("geojson", "gpx", "kml")
KINDS = ("points", "lines", "polygons", "mixed", "unicode", "extremes", "empty", "many")
NAMES = ("alpha", "bravo", "charlie", "delta")
ODD_NAMES = ("مرحبا", "日本語", "Zürich", 'say "hi"', "a<b & c>d", "comma, inside", "")
EXTREMES = ((-180.0, -90.0), (180.0, 90.0), (0.0, 0.0), (-0.000001, 0.000001))

Point = tuple[float, float]
Shape = tuple[str, str, list[Point]]


def point(rng, kind: str) -> Point:
    if kind == "extremes":
        return rng.choice(EXTREMES)
    return round(rng.uniform(-179, 179), 6), round(rng.uniform(-85, 85), 6)


def shape(rng, kind: str, geometry: str) -> Shape:
    name = rng.choice(ODD_NAMES if kind == "unicode" else NAMES)
    if geometry == "points":
        return geometry, name, [point(rng, kind)]
    points = [point(rng, kind) for _ in range(rng.randint(3, 12))]
    if geometry == "polygons":
        lon, lat = round(rng.uniform(-170, 170), 6), round(rng.uniform(-75, 75), 6)
        width, height = round(rng.uniform(0.1, 5), 6), round(rng.uniform(0.1, 5), 6)
        east, north = round(lon + width, 6), round(lat + height, 6)
        points = [(lon, lat), (east, lat), (east, north), (lon, north), (lon, lat)]
    return geometry, name, points


def shapes(rng, kind: str) -> list[Shape]:
    if kind == "empty":
        return []
    count = rng.randint(300, 800) if kind == "many" else rng.randint(2, 10)
    fixed = kind if kind in ("points", "lines", "polygons") else None
    return [shape(rng, kind, fixed or rng.choice(("points", "lines", "polygons"))) for _ in range(count)]


def geojson_geometry(geometry: str, points: list[Point]) -> dict:
    pairs = [list(pair) for pair in points]
    if geometry == "points":
        return {"type": "Point", "coordinates": pairs[0]}
    if geometry == "lines":
        return {"type": "LineString", "coordinates": pairs}
    return {"type": "Polygon", "coordinates": [pairs]}


def geojson(found: list[Shape]) -> str:
    features = [
        {"type": "Feature", "properties": {"id": number, "name": name}, "geometry": geojson_geometry(geometry, points)}
        for number, (geometry, name, points) in enumerate(found, 1)
    ]
    return json.dumps({"type": "FeatureCollection", "features": features}, ensure_ascii=False) + "\n"


def number_text(value: float) -> str:
    return f"{value:.6f}"


def gpx_position(pair: Point) -> str:
    return f"lat={quoteattr(number_text(pair[1]))} lon={quoteattr(number_text(pair[0]))}"


def gpx(found: list[Shape]) -> str:
    rows = [
        '<?xml version="1.0" encoding="UTF-8"?>',
        '<gpx version="1.1" creator="mockdata" xmlns="http://www.topografix.com/GPX/1/1">',
    ]
    rows += [f"<wpt {gpx_position(points[0])}><name>{escape(name)}</name></wpt>" for geometry, name, points in found if geometry == "points"]
    for geometry, name, points in found:
        if geometry != "points":
            track = "".join(f"<trkpt {gpx_position(pair)}/>" for pair in points)
            rows.append(f"<trk><name>{escape(name)}</name><trkseg>{track}</trkseg></trk>")
    return "\n".join([*rows, "</gpx>", ""])


def kml_coordinates(points: list[Point]) -> str:
    return " ".join(f"{number_text(lon)},{number_text(lat)},0" for lon, lat in points)


def kml_geometry(geometry: str, points: list[Point]) -> str:
    coordinates = f"<coordinates>{kml_coordinates(points)}</coordinates>"
    if geometry == "points":
        return f"<Point>{coordinates}</Point>"
    if geometry == "lines":
        return f"<LineString>{coordinates}</LineString>"
    return f"<Polygon><outerBoundaryIs><LinearRing>{coordinates}</LinearRing></outerBoundaryIs></Polygon>"


def kml(found: list[Shape]) -> str:
    rows = ['<?xml version="1.0" encoding="UTF-8"?>', '<kml xmlns="http://www.opengis.net/kml/2.2">', "<Document>"]
    rows += [
        f"<Placemark><name>{escape(name)}</name>{kml_geometry(geometry, points)}</Placemark>"
        for geometry, name, points in found
    ]
    return "\n".join([*rows, "</Document>", "</kml>", ""])


RENDER = {"geojson": geojson, "gpx": gpx, "kml": kml}


@FAMILIES.register("geodata")
def geodata(seed: int, count: int) -> Iterator[Member]:
    for index in range(count):
        rng = derive(seed, "geodata", index)
        extension = FORMATS[index % len(FORMATS)]
        kind = KINDS[index // len(FORMATS) % len(KINDS)]
        yield f"geodata_{index:04d}_{kind}.{extension}", RENDER[extension](shapes(rng, kind)).encode()
