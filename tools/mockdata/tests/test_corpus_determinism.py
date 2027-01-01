import pytest

from corpus_digest import directory_digest
from mockdata.corpus import FAMILIES, SCALED, write_corpus
from mockdata.corpus import captions, contacts, geodata, textshapes

COUNTS = {
    "delimited": (120, 60),
    "images": (80, 30),
    "jpeg_app14": (216, 20),
    "jsonnumbers": (506, 30),
    "parquet": (60, 10),
    "parquet_large": (8, 3),
    "parquet_wide": (16, 8),
    "workbook": (60, 10),
    "xls": (60, 10),
    "zip-reader": (12, 4),
} | {
    module.__name__.rsplit(".", 1)[1]: (len(module.FORMATS) * len(module.KINDS), 8)
    for module in (captions, contacts, geodata, textshapes)
}


@pytest.mark.parametrize("family", [name for name in FAMILIES if name != "producers"])
def test_a_family_repeats_for_one_seed_grows_by_prefix_and_changes_with_the_seed(tmp_path, family):
    if family == "docx":
        pytest.importorskip("docx")
    count, prefix = COUNTS.get(family, (40, 8))
    scale = "ci" if family in SCALED else None

    def write(seed, size, name):
        return write_corpus(family, seed, size, tmp_path / name, scale)

    assert write(1, count, "a") == write(1, count, "b") == directory_digest(tmp_path / "a") == directory_digest(tmp_path / "b")
    smaller = write(1, prefix, "small")
    small = list((tmp_path / "small").iterdir())
    assert len(small) == prefix and len(list((tmp_path / "a").iterdir())) == count
    for path in small:
        assert path.read_bytes() == (tmp_path / "a" / path.name).read_bytes()
    if family == "jsonnumbers":
        assert write(2, count, "other") != directory_digest(tmp_path / "a")
    else:
        assert write(2, prefix, "other") != smaller
