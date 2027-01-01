import io
import json
import zipfile
from pathlib import Path

import numpy
import pytest

from corpus_digest import directory_digest
from mockdata.corpus import derive, write_corpus
from mockdata.corpus import producers as module
from mockdata.corpus.producers import PAIRS, installed

EXPECTED = Path(__file__).resolve().parents[3] / "scripts" / "corpus" / "producers.expected.json"
MAGIC = {
    "pdf": b"%PDF-",
    "png": b"\x89PNG",
    "jpg": b"\xff\xd8",
    "gif": b"GIF8",
    "tif": b"II*\x00",
    "arrow": b"ARROW1",
    "parquet": b"PAR1",
}
SMALL = [pair for pair in PAIRS if pair.name.endswith("-small") and pair.producer != "libreoffice" and installed(pair.producer)]


def build(pair, seed=1):
    return pair.build(derive(seed, "producers", pair.name))


def test_the_pair_names_are_unique_and_end_in_a_size():
    names = [pair.name for pair in PAIRS]
    assert len(set(names)) == len(names)
    assert all(name.rsplit("-", 1)[1] in ("small", "large", "16bit", "8bit") for name in names)


def test_every_pair_is_listed_in_the_expected_file_and_the_reverse():
    listed = json.loads(EXPECTED.read_text())["pairs"]
    assert set(listed) == {pair.name for pair in PAIRS}
    for pair in PAIRS:
        entry = listed[pair.name]
        assert entry["producer"] == pair.producer
        assert entry["format"] == pair.extension
        assert entry["expect"] in ("converts", "refused")
        assert entry["to"]
        assert entry["expect"] == "converts" or isinstance(entry["issue"], int)


@pytest.mark.parametrize("pair", SMALL, ids=lambda pair: pair.name)
def test_a_small_pair_repeats_for_one_seed_and_has_its_magic_bytes(pair):
    first = build(pair)
    assert first == build(pair)
    assert first.startswith(MAGIC.get(pair.extension, b"")) and len(first) < 1 << 20


def test_another_seed_gives_another_file():
    pytest.importorskip("pyarrow")
    pair = next(pair for pair in PAIRS if pair.name == "pyarrow-parquet-snappy-small")
    assert build(pair, 1) != build(pair, 2)


def test_the_family_names_each_file_after_its_pair_and_prints_a_repeatable_digest(tmp_path, monkeypatch):
    monkeypatch.setenv("IQLEB_PRODUCERS", "pillow")
    first = write_corpus("producers", 1, 100, tmp_path / "a")
    second = write_corpus("producers", 1, 100, tmp_path / "b")
    names = {path.name for path in (tmp_path / "a").iterdir()}
    expected = {f"{pair.name}.{pair.extension}" for pair in PAIRS if pair.producer == "pillow"}
    assert first == second == directory_digest(tmp_path / "a")
    assert names == expected


def test_a_producer_that_is_not_installed_writes_nothing(monkeypatch):
    monkeypatch.setattr(module, "installed", lambda producer: producer != "pillow")
    monkeypatch.setenv("IQLEB_PRODUCERS", "pillow")
    with pytest.raises(StopIteration):
        next(module.producers(1, 100))


def test_the_count_limits_the_files(tmp_path, monkeypatch):
    monkeypatch.setenv("IQLEB_PRODUCERS", "pillow")
    write_corpus("producers", 1, 2, tmp_path)
    assert len(list(tmp_path.iterdir())) == 2


@pytest.mark.skipif(not module.soffice_available(), reason="LibreOffice is not installed")
def test_libreoffice_writes_a_workbook_that_opens_as_a_zip():
    pair = next(pair for pair in PAIRS if pair.name == "libreoffice-ods-small")
    data = build(pair)
    with zipfile.ZipFile(io.BytesIO(data)) as package:
        assert "content.xml" in package.namelist()


def test_each_spreadsheet_pair_gives_the_values_its_file_was_made_from(monkeypatch):
    monkeypatch.setattr(module, "installed", lambda producer: producer == "libreoffice")
    monkeypatch.setattr(module, "soffice_convert", lambda source, name, target: source)
    monkeypatch.delenv("IQLEB_PRODUCERS", raising=False)
    members = dict(module.producers(1, 100))
    spreadsheets = [pair for pair in PAIRS if pair.producer == "libreoffice" and pair.extension in ("ods", "xlsx")]
    assert spreadsheets
    for pair in spreadsheets:
        assert members[f"{pair.name}.values.csv"] == members[f"{pair.name}.{pair.extension}"]
    assert sum(name.endswith(".values.csv") for name in members) == len(spreadsheets)


LOSSLESS_JPEG = {
    "tifffile-tiff-ljpeg-grey-small": (1, 8, False),
    "tifffile-tiff-ljpeg-rgb-small": (6, 8, False),
    "tifffile-tiff-ljpeg-rgb-tiled-small": (6, 8, True),
    "tifffile-tiff-ljpeg-rgb-12bit-small": (6, 12, False),
}


@pytest.mark.parametrize("name", LOSSLESS_JPEG)
def test_a_tifffile_lossless_jpeg_pair_writes_the_gradient_back_exactly_in_its_page_kind(name):
    tifffile = pytest.importorskip("tifffile")
    pytest.importorskip("imagecodecs")
    photometric, bits, tiled = LOSSLESS_JPEG[name]
    base = module.gradient(64, 48).astype("u2") * (8 if bits == 12 else 1)
    source = base if photometric == 1 else numpy.stack([base, base[::-1], base], -1)
    pair = next(pair for pair in PAIRS if pair.name == name)
    with tifffile.TiffFile(io.BytesIO(build(pair))) as written:
        page = written.pages[0]
        assert (page.compression, page.photometric, page.bitspersample, page.is_tiled) == (7, photometric, bits, tiled)
        assert numpy.array_equal(page.asarray(), source)


def test_tifffile_counts_as_installed_only_with_imagecodecs(monkeypatch):
    present = module.importlib.util.find_spec
    monkeypatch.setattr(module.importlib.util, "find_spec", lambda name: None if name == "imagecodecs" else present(name))
    assert not installed("tifffile")
