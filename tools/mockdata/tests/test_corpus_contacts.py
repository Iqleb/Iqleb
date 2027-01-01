import re
from datetime import datetime

import pytest

from mockdata.corpus import write_corpus
from mockdata.corpus.contacts import ESCAPED_TEXT, FOLD_OCTETS, FORMATS, KINDS, escape, fold

FULL = len(FORMATS) * len(KINDS)
BLOCK = {"vcf": "VCARD", "ics": "VEVENT"}


@pytest.fixture(scope="module")
def root(tmp_path_factory):
    out = tmp_path_factory.mktemp("contacts")
    write_corpus("contacts", 5, FULL, out)
    return out


def unfolded(path):
    return path.read_bytes().decode("utf-8-sig").replace("\r\n ", "").split("\r\n")


def test_every_format_gets_every_kind(root):
    for extension in FORMATS:
        kinds = sorted(path.stem.split("_")[2] for path in root.glob("*." + extension))
        assert kinds == sorted(KINDS)


def test_lines_end_in_crlf_and_fit_the_fold_width(root):
    for path in root.iterdir():
        data = path.read_bytes()
        assert data.count(b"\n") == data.count(b"\r\n")
        for line in data.removeprefix(b"\xef\xbb\xbf").split(b"\r\n"):
            assert len(line) <= FOLD_OCTETS
            line.decode("utf-8")


def test_blocks_balance_and_only_the_empty_kind_has_none(root):
    for path in root.iterdir():
        lines = unfolded(path)
        block = BLOCK[path.suffix[1:]]
        opened = lines.count(f"BEGIN:{block}")
        assert opened == lines.count(f"END:{block}")
        assert bool(opened) == ("empty" not in path.stem)


def test_events_end_after_they_start(root):
    for path in root.glob("*.ics"):
        stamps = [line for line in unfolded(path) if line.startswith(("DTSTART", "DTEND"))]
        for start, end in zip(stamps[::2], stamps[1::2]):
            values = [line.rsplit(":", 1)[1] for line in (start, end)]
            layout = "%Y%m%d" if len(values[0]) == 8 else "%Y%m%dT%H%M%SZ"
            assert datetime.strptime(values[0], layout) < datetime.strptime(values[1], layout)


def test_identities_are_synthetic(root):
    for path in root.iterdir():
        for line in unfolded(path):
            if line.startswith(("EMAIL:", "UID:")):
                assert line.endswith("@example.com")
            if line.startswith("TEL:"):
                assert re.fullmatch(r"TEL:\+1-202-555-01\d\d", line)


@pytest.mark.parametrize("text", ESCAPED_TEXT)
def test_escaping_leaves_no_bare_delimiter(text):
    assert not re.search(r"(?<!\\)(?:\\\\)*[,;\n]", escape(text))


def test_folding_is_reversible_without_splitting_a_character():
    line = "NOTE:" + "日本語🚀" * 60
    assert fold(line).replace("\r\n ", "") == line
