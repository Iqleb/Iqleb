import re

import pytest

from mockdata.corpus import write_corpus
from mockdata.corpus.captions import FORMATS, KINDS

FULL = len(FORMATS) * len(KINDS)
TIMING = {
    "srt": re.compile(r"^(\d\d):(\d\d):(\d\d),(\d{3}) --> (\d\d):(\d\d):(\d\d),(\d{3})$", re.M),
    "vtt": re.compile(r"^(\d\d):(\d\d):(\d\d)\.(\d{3}) --> (\d\d):(\d\d):(\d\d)\.(\d{3})(?: [\w:% ]+)?$", re.M),
}


@pytest.fixture(scope="module")
def members(tmp_path_factory):
    root = tmp_path_factory.mktemp("captions")
    write_corpus("captions", 5, FULL, root)
    return {path.name: path.read_bytes() for path in root.iterdir()}


def of(members, extension):
    for name, data in members.items():
        if name.endswith("." + extension):
            yield name.split("_", 2)[2].rsplit(".", 1)[0], data.decode("utf-8-sig").replace("\r\n", "\n")


def test_every_format_gets_every_kind(members):
    for extension in FORMATS:
        assert sorted(kind for kind, _ in of(members, extension)) == sorted(KINDS)


def test_only_the_bom_crlf_kind_has_a_bom_and_crlf(members):
    for name, data in members.items():
        marked = "bom_crlf" in name
        assert data.startswith(b"\xef\xbb\xbf") == marked
        assert (b"\r\n" in data) == marked


@pytest.mark.parametrize("extension", ["srt", "vtt"])
def test_every_cue_ends_after_it_starts(members, extension):
    for kind, text in of(members, extension):
        timings = TIMING[extension].findall(text)
        assert len(timings) == text.count("-->")
        assert bool(timings) == (kind != "empty")
        for parts in timings:
            values = [int(part) for part in parts]
            start, end = (values[0:4], values[4:8])
            assert start < end


def test_srt_cues_are_numbered_in_order(members):
    for _, text in of(members, "srt"):
        numbers = [int(block.split("\n")[0]) for block in text.strip().split("\n\n") if block]
        assert numbers == list(range(1, len(numbers) + 1))


def test_vtt_has_its_header_and_escapes_markup(members):
    for _, text in of(members, "vtt"):
        assert text.startswith("WEBVTT\n\n")
        assert "<" not in text


def test_every_lrc_line_is_a_tag_or_timed_text(members):
    for _, text in of(members, "lrc"):
        for row in text.splitlines():
            assert re.match(r"^(\[(ti|ar):mockdata\]|(\[\d\d:\d\d\.\d\d\])+.+)$", row)
