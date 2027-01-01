import json
import xml.etree.ElementTree as ET

import pytest

from mockdata.corpus import write_corpus
from mockdata.corpus.geodata import FORMATS, KINDS, ODD_NAMES

FULL = len(FORMATS) * len(KINDS)


@pytest.fixture(scope="module")
def root(tmp_path_factory):
    out = tmp_path_factory.mktemp("geodata")
    write_corpus("geodata", 5, FULL, out)
    return out


def positions(path):
    if path.suffix == ".geojson":
        for feature in json.loads(path.read_text(encoding="utf-8"))["features"]:
            stack = [feature["geometry"]["coordinates"]]
            while stack:
                item = stack.pop()
                if isinstance(item[0], float):
                    yield tuple(item)
                else:
                    stack.extend(item)
        return
    for element in ET.parse(path).getroot().iter():
        if "lat" in element.attrib:
            yield float(element.attrib["lon"]), float(element.attrib["lat"])
        elif element.tag.endswith("}coordinates"):
            for triple in element.text.split():
                lon, lat, _ = map(float, triple.split(","))
                yield lon, lat


def test_every_format_gets_every_kind(root):
    for extension in FORMATS:
        kinds = sorted(path.stem.split("_")[2] for path in root.glob("*." + extension))
        assert kinds == sorted(KINDS)


def test_every_file_parses_and_stays_on_the_globe(root):
    for path in root.iterdir():
        found = list(positions(path))
        assert bool(found) == ("empty" not in path.stem), path.name
        assert all(-180 <= lon <= 180 and -90 <= lat <= 90 for lon, lat in found)


def test_polygon_rings_close(root):
    for path in root.glob("*.geojson"):
        for feature in json.loads(path.read_text(encoding="utf-8"))["features"]:
            if feature["geometry"]["type"] == "Polygon":
                ring = feature["geometry"]["coordinates"][0]
                assert len(ring) >= 4 and ring[0] == ring[-1]


def test_names_with_markup_survive_xml(root):
    for path in root.glob("*unicode.kml"):
        names = [element.text or "" for element in ET.parse(path).getroot().iter() if element.tag.endswith("}name")]
        assert names and set(names) <= set(ODD_NAMES)
