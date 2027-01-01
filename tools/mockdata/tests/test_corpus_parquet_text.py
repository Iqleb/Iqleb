import re

import pyarrow.parquet as pq

from mockdata.corpus import write_corpus
from mockdata.corpus.parquet_text import ENCODINGS

NAME = re.compile(r"text_\d{4}_(flat|list)_([a-z_]+?)_(dict|plain|deltalen|deltabyte)_(ok|r\d+)\.parquet")


def test_names_carry_the_defect_kind_and_the_first_bad_row(tmp_path):
    write_corpus("parquet_text", 3, 120, tmp_path)
    kinds, shapes, encodings = set(), set(), set()
    for path in tmp_path.iterdir():
        shape, kind, encoding, expected = NAME.fullmatch(path.name).groups()
        kinds.add(kind)
        shapes.add(shape)
        encodings.add(encoding)
        assert (kind == "none") == (expected == "ok"), path.name
        if expected != "ok":
            assert 1 <= int(expected[1:]) <= pq.ParquetFile(path).metadata.num_rows, path.name
    assert kinds == {"none", "lone_continuation", "truncated", "split", "bad_lead"}
    assert shapes == {"flat", "list"}
    assert encodings == set(ENCODINGS)


def test_files_without_a_defect_read_back_and_some_span_more_than_one_batch(tmp_path):
    write_corpus("parquet_text", 3, 120, tmp_path)
    rows = []
    for path in tmp_path.iterdir():
        rows.append(pq.ParquetFile(path).metadata.num_rows)
        if path.name.endswith("_ok.parquet"):
            assert pq.read_table(path).num_rows == rows[-1]
            pq.read_table(path).to_pylist()
    assert max(rows) > 8192
