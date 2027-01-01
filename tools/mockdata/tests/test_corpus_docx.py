import io
import zipfile

import pytest

from mockdata.corpus import write_corpus

pytest.importorskip("docx")


def test_every_member_is_pinned_and_opens(tmp_path):
    from docx import Document

    write_corpus("docx", 3, 30, tmp_path)
    kinds = set()
    for path in tmp_path.iterdir():
        kinds.add(path.stem.split("_")[2])
        with zipfile.ZipFile(path) as package:
            assert {info.date_time for info in package.infolist()} == {(2000, 1, 1, 0, 0, 0)}
        Document(io.BytesIO(path.read_bytes()))
    assert kinds == {"plain", "headings", "table", "runs", "empty", "long"}
