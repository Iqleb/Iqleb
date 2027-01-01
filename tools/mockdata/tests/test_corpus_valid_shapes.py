import struct
import zipfile

import pytest

from mockdata.corpus import write_corpus
from mockdata.corpus.valid_shapes import CASES


def test_every_case_is_named_in_the_output(tmp_path):
    write_corpus("valid_shapes", 3, len(CASES), tmp_path, "ci")
    assert sorted(path.name.rsplit("_", 1)[0] for path in tmp_path.iterdir()) == sorted(name for name, _, _ in CASES)


def test_the_maxima_are_present(tmp_path):
    write_corpus("valid_shapes", 3, len(CASES), tmp_path, "ci")
    columns = zipfile.ZipFile(next(tmp_path.glob("xlsx_max_columns_*"))).read("xl/worksheets/sheet1.xml")
    rows = zipfile.ZipFile(next(tmp_path.glob("xlsx_max_rows_*"))).read("xl/worksheets/sheet1.xml")
    sheets = zipfile.ZipFile(next(tmp_path.glob("xlsx_many_sheets_*"))).namelist()
    assert b'r="XFD1"' in columns
    assert b'r="A1048576"' in rows
    assert sum(name.startswith("xl/worksheets/") for name in sheets) == 500


def test_the_files_stay_small(tmp_path):
    write_corpus("valid_shapes", 3, 300, tmp_path, "ci")
    assert sum(path.stat().st_size for path in tmp_path.iterdir()) < 64 * 1024 * 1024


def test_the_nightly_tier_is_refused_until_it_is_generated(tmp_path):
    with pytest.raises(ValueError, match="not generated yet"):
        write_corpus("valid_shapes", 1, 1, tmp_path, "nightly")


def test_an_unscaled_family_refuses_a_scale(tmp_path):
    with pytest.raises(ValueError, match="no scale tiers"):
        write_corpus("delimited", 1, 1, tmp_path, "ci")


def records(path):
    data = path.read_bytes()[1536:]
    found, at = [], 0
    while data[at : at + 2] != b"\x00\x00":
        kind, length = struct.unpack_from("<HH", data, at)
        found.append(kind)
        at += 4 + length
    return found


def test_the_globals_of_the_no_eof_workbook_run_into_the_sheet(tmp_path):
    write_corpus("valid_shapes", 3, len(CASES), tmp_path, "ci")
    kinds = records(next(tmp_path.glob("xls_no_eof_globals_*")))
    assert kinds == [0x0809, 0x0042, 0x0085, 0x0809, 0x0204, 0x0204, 0x000A]


def test_the_nested_substream_closes_before_the_last_cell(tmp_path):
    write_corpus("valid_shapes", 3, 4 * len(CASES), tmp_path, "ci")
    for path in tmp_path.glob("xls_nested_substream_*"):
        sheet = records(path)[4:]
        depths, depth = [], 0
        for kind in sheet:
            depth += kind == 0x0809
            depths.append(depth)
            depth -= kind == 0x000A
        assert max(depths) >= 2
        assert [kind for kind, depth in zip(sheet, depths) if depth == 1] == [0x0809, 0x0204, 0x0204, 0x000A]
