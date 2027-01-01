import csv
import io
import json
import xml.etree.ElementTree as ET

import pytest

from mockdata.corpus import write_corpus
from mockdata.corpus.textshapes import FIELDS, FORMATS, KINDS, QUOTING

FULL = len(FORMATS) * len(KINDS)


@pytest.fixture(scope="module")
def root(tmp_path_factory):
    out = tmp_path_factory.mktemp("textshapes")
    write_corpus("textshapes", 5, FULL, out)
    return out


def rows(path):
    body = path.read_bytes().decode("utf-8-sig")
    if path.suffix == ".csv":
        return list(csv.DictReader(io.StringIO(body, newline="")))
    if path.suffix == ".jsonl":
        return [json.loads(line) for line in body.splitlines()]
    return [
        {"id": element.get("id"), **{child.tag: child.text or "" for child in element}}
        for element in ET.fromstring(body.encode())
    ]


def test_every_format_gets_every_kind(root):
    for extension in FORMATS:
        kinds = sorted(path.stem.split("_", 2)[2] for path in root.glob("*." + extension))
        assert kinds == sorted(KINDS)


def test_every_file_parses_with_ids_in_order(root):
    for path in root.iterdir():
        found = rows(path)
        assert [int(row["id"]) for row in found] == list(range(len(found)))
        assert bool(found) == ("header_only" not in path.stem)


def test_bom_and_crlf_appear_only_in_their_kinds(root):
    for path in root.iterdir():
        data = path.read_bytes()
        kind = path.stem.split("_", 2)[2]
        assert data.startswith(b"\xef\xbb\xbf") == (kind == "bom")
        if kind == "crlf":
            assert data.count(b"\r\n") == data.count(b"\n") > 0
        else:
            assert b"\r\n" not in data


def test_quoted_values_round_trip(root):
    for path in root.glob("*quoting*"):
        values = {row["name"] for row in rows(path)} | {row["note"] for row in rows(path)}
        assert values and values <= set(QUOTING)


def test_sparse_jsonl_and_xml_omit_fields(root):
    for extension in ("jsonl", "xml"):
        (path,) = root.glob(f"*sparse.{extension}")
        found = rows(path)
        assert set(found[0]) == set(FIELDS)
        assert any(set(row) != set(FIELDS) for row in found[1:])
