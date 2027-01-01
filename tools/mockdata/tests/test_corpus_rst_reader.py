from mockdata.corpus import write_corpus
from mockdata.corpus.rst_reader import KINDS, TARGET


def test_every_kind_is_utf8_text_with_targets(tmp_path):
    write_corpus("rst-reader", 5, 9, tmp_path)
    files = sorted(tmp_path.iterdir())
    assert sorted(path.stem.rsplit("_", 1)[1] for path in files) == sorted(KINDS * 3)
    for path in files:
        assert path.read_bytes().decode("utf-8").count(TARGET) == 3
